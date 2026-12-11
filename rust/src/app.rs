use crate::config::Config;
use crate::history::{self, DiskHistory};
use crate::hud::{self, DiskSpark};
use crate::icons::Icons;
use crate::model::{AppEntry, DiskStat, GpuInfo, MemHw, Metrics};
use crate::panel::{self, Action};
use crate::sampler::{self, SamplerHandle};
use crate::sysinfo;
use crate::theme;
use crate::tray::{TrayEvent, TrayState};
use crate::winapi;
use crossbeam_channel::{unbounded, Receiver, Sender};
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;

const PANEL_ANIM: f32 = 0.28;

static SHOW_REQUEST: AtomicBool = AtomicBool::new(false);

pub fn request_show() {
    SHOW_REQUEST.store(true, Ordering::Relaxed);
}

#[derive(Clone, Copy)]
struct PanelAnim {
    start: Instant,
    from: Rect,
    to: Rect,
    opening: bool,
}

impl PanelAnim {
    fn progress(&self) -> (f32, Rect) {
        let t = (self.start.elapsed().as_secs_f32() / PANEL_ANIM).clamp(0.0, 1.0);
        let eased = 1.0 - (1.0 - t).powi(3);
        let rect = Rect::from_min_size(
            Pos2::new(
                self.from.left() + (self.to.left() - self.from.left()) * eased,
                self.from.top() + (self.to.top() - self.from.top()) * eased,
            ),
            Vec2::new(
                self.from.width() + (self.to.width() - self.from.width()) * eased,
                self.from.height() + (self.to.height() - self.from.height()) * eased,
            ),
        );
        (t, rect)
    }
}

struct HoverWatch {
    hwnd: AtomicIsize,
    enabled: AtomicBool,
    hovered: AtomicBool,
}

impl HoverWatch {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            hwnd: AtomicIsize::new(0),
            enabled: AtomicBool::new(false),
            hovered: AtomicBool::new(false),
        })
    }

    fn set_window(&self, hwnd: HWND) {
        self.hwnd.store(hwnd.0 as isize, Ordering::Relaxed);
    }

    fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    fn hovered(&self) -> bool {
        self.hovered.load(Ordering::Relaxed)
    }

    fn reset(&self) {
        self.hovered.store(false, Ordering::Relaxed);
    }
}

fn spawn_hover_watcher(ctx: egui::Context, watch: Arc<HoverWatch>) {
    std::thread::spawn(move || {
        let mut last = false;
        loop {
            let inside = if watch.enabled.load(Ordering::Relaxed) {
                let raw = watch.hwnd.load(Ordering::Relaxed);
                if raw == 0 {
                    false
                } else {
                    winapi::point_in_window(HWND(raw as *mut core::ffi::c_void))
                }
            } else {
                false
            };
            if inside != last {
                last = inside;
                watch.hovered.store(inside, Ordering::Relaxed);
                ctx.request_repaint();
            }
            std::thread::sleep(Duration::from_millis(90));
        }
    });
}

pub struct App {
    cfg: Config,
    latest: Option<Metrics>,
    shared: Arc<Mutex<Option<Metrics>>>,
    sampler: Option<SamplerHandle>,
    history: DiskHistory,
    sparks: DiskSpark,
    icons: Icons,
    hwnd: Option<HWND>,
    positioned: bool,
    last_hud_height: f32,
    last_click_through: Option<bool>,
    last_topmost: Option<bool>,
    last_autostart: bool,
    current_alpha: f32,
    last_alpha: f32,
    hover: Arc<HoverWatch>,
    tray: Option<TrayState>,
    tray_attempted: bool,
    events: Receiver<TrayEvent>,
    events_tx: Sender<TrayEvent>,
    pos_dirty: Option<Instant>,
    panel_open: bool,
    panel_anim: Option<PanelAnim>,
    panel_applied: Option<Rect>,
    panel_region: bool,
    hud_rect: Rect,
    chart: panel::ChartView,
    adjusting: bool,
    toast: Option<(String, Instant)>,
    demo: bool,
    demo_started: Instant,
    demo_next: Instant,
    auto_panel: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, demo: bool, auto_panel: bool) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        install_visuals(&cc.egui_ctx);

        let (tx, rx) = unbounded::<TrayEvent>();
        let hover = HoverWatch::new();
        spawn_hover_watcher(cc.egui_ctx.clone(), hover.clone());

        let cfg = if demo {
            Config::default()
        } else {
            Config::load()
        };
        winapi::spawn_show_listener(cc.egui_ctx.clone());
        let shared = Arc::new(Mutex::new(None));
        let sampler = if demo {
            None
        } else {
            Some(sampler::spawn(
                cc.egui_ctx.clone(),
                cfg.interval,
                shared.clone(),
            ))
        };
        let mut history = if demo {
            DiskHistory::load(
                std::env::temp_dir().join(format!("syshud-demo-{}.json", std::process::id())),
            )
        } else {
            DiskHistory::load(sysinfo::history_path())
        };
        let mut sparks = DiskSpark::new();
        if demo {
            let sample = demo_metrics(0.0);
            history.seed_demo(&sample.disks, &sample.apps);
            sparks.seed_demo(&sample.disks);
        }
        let now = Instant::now();
        let app = Self {
            current_alpha: cfg.opacity,
            last_alpha: 0.0,
            last_autostart: cfg.autostart,
            cfg,
            latest: None,
            shared,
            sampler,
            history,
            sparks,
            icons: Icons::new(cc.egui_ctx.clone()),
            hwnd: None,
            positioned: false,
            last_hud_height: 0.0,
            last_click_through: None,
            last_topmost: None,
            hover,
            tray: None,
            tray_attempted: false,
            events: rx,
            events_tx: tx,
            pos_dirty: None,
            panel_open: false,
            panel_anim: None,
            panel_applied: None,
            panel_region: false,
            hud_rect: Rect::from_min_size(
                Pos2::new(100.0, 100.0),
                Vec2::new(hud::HUD_W, hud::BASE_H),
            ),
            chart: panel::ChartView::default(),
            adjusting: false,
            toast: None,
            demo,
            demo_started: now,
            demo_next: now,
            auto_panel,
        };
        if !demo && app.cfg.autostart {
            sysinfo::set_autostart(true);
        }
        app
    }

    fn ensure_window(&mut self, ctx: &egui::Context) {
        if self.hwnd.is_some() {
            return;
        }
        let Some(hwnd) = winapi::find_window("SysHUD") else {
            return;
        };
        self.hwnd = Some(hwnd);
        winapi::mark_tool_window(hwnd);
        winapi::set_topmost(hwnd, self.cfg.always_on_top);
        self.last_topmost = Some(self.cfg.always_on_top);
        winapi::set_alpha(hwnd, self.current_alpha);

        let ppp = ctx.pixels_per_point();
        let area = winapi::work_area(hwnd).unwrap_or((0, 0, 1920, 1080));
        let valid = self
            .cfg
            .x
            .zip(self.cfg.y)
            .is_some_and(|(x, y)| winapi::point_on_screen(x, y));
        let (x, y) = if valid {
            (self.cfg.x.unwrap(), self.cfg.y.unwrap())
        } else {
            (
                area.2 - (hud::HUD_W * ppp) as i32 - 24,
                area.1 + 60,
            )
        };
        winapi::set_position(hwnd, x, y);
        self.cfg.x = Some(x);
        self.cfg.y = Some(y);
        self.positioned = true;
        self.last_click_through = None;
    }

    fn ensure_tray(&mut self, ctx: &egui::Context) {
        if self.tray.is_none() && !self.tray_attempted {
            self.tray_attempted = true;
            self.tray = TrayState::create(&self.cfg, ctx, self.events_tx.clone());
            log(if self.tray.is_some() {
                "tray created"
            } else {
                "tray create failed"
            });
        }
    }

    fn drain_events(&mut self, ctx: &egui::Context) {
        while let Ok(message) = self.events.try_recv() {
            match message {
                TrayEvent::Menu(id) => match id.as_str() {
                    "open" => self.open_panel(ctx),
                    "hud" => {
                        self.cfg.show_hud = !self.cfg.show_hud;
                        self.apply_config(ctx);
                    }
                    "passthrough" => {
                        self.cfg.passthrough = !self.cfg.passthrough;
                        if self.adjusting && !self.cfg.passthrough {
                            self.adjusting = false;
                        }
                        self.apply_config(ctx);
                    }
                    "quit" => self.quit(ctx),
                    _ => {}
                },
                TrayEvent::Click => self.open_panel(ctx),
                TrayEvent::DoubleClick => {
                    self.cfg.show_hud = !self.cfg.show_hud;
                    self.apply_config(ctx);
                }
            }
        }
        if SHOW_REQUEST.swap(false, Ordering::Relaxed) {
            self.open_panel(ctx);
        }
    }

    fn ingest(&mut self, metrics: Metrics, ctx: &egui::Context) {
        self.history
            .add(&metrics.disks, &metrics.apps, Some(history::now_secs()));
        self.sparks
            .update(&metrics.disks, history::now_secs());
        let mut entries: Vec<AppEntry> = Vec::new();
        for kind in ["cpu", "gpu", "mem"] {
            for app in metrics.top(kind, 10) {
                entries.push(AppEntry {
                    name: app.name.clone(),
                    pid: app.pid,
                    ..Default::default()
                });
            }
        }
        self.icons.resolve(ctx, entries.iter());
        self.latest = Some(metrics);
    }

    fn update_height(&mut self, ctx: &egui::Context) {
        if self.panel_open {
            return;
        }
        let rows = self
            .latest
            .as_ref()
            .map(|metrics| metrics.disks.len().min(8))
            .unwrap_or(0);
        let height = hud::height_for(rows);
        if (height - self.last_hud_height).abs() < 0.5 {
            return;
        }
        self.last_hud_height = height;
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
            hud::HUD_W,
            height,
        )));
        if let (Some(hwnd), Some((_, top, _, bottom))) = (self.hwnd, self.hwnd.and_then(winapi::work_area)) {
            if let Some((_, y, _, _)) = winapi::window_rect(hwnd) {
                let ppp = ctx.pixels_per_point();
                let physical_h = (height * ppp).round() as i32;
                if y + physical_h > bottom {
                    winapi::set_position(hwnd, self.cfg.x.unwrap_or(0), (bottom - physical_h).max(top));
                }
            }
        }
    }

    fn update_position(&mut self) {
        if self.panel_open {
            return;
        }
        let Some(hwnd) = self.hwnd else { return };
        let Some((left, top, _, _)) = winapi::window_rect(hwnd) else {
            return;
        };
        if self.cfg.x != Some(left) || self.cfg.y != Some(top) {
            self.cfg.x = Some(left);
            self.cfg.y = Some(top);
            self.pos_dirty = Some(Instant::now());
        }
        if let Some(started) = self.pos_dirty {
            if started.elapsed() >= Duration::from_millis(500) {
                self.pos_dirty = None;
                if !self.demo {
                    self.cfg.save();
                }
            }
        }
    }

    fn update_alpha(&mut self, ctx: &egui::Context) {
        let target = if self.panel_open {
            self.cfg.opacity
        } else if !self.cfg.show_hud {
            0.0
        } else if self.adjusting {
            self.cfg.opacity
        } else if self.cfg.passthrough && self.hover.hovered() {
            self.cfg.hover_opacity
        } else {
            self.cfg.opacity
        };
        if (target - self.current_alpha).abs() < 0.004 {
            self.current_alpha = target;
        } else {
            self.current_alpha += (target - self.current_alpha) * 0.28;
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        if let Some(hwnd) = self.hwnd {
            if (self.current_alpha - self.last_alpha).abs() < 0.002 {
                return;
            }
            winapi::set_alpha(hwnd, self.current_alpha);
            self.last_alpha = self.current_alpha;
        }
    }

    fn update_hover(&mut self) {
        let enabled = self.cfg.passthrough
            && !self.panel_open
            && self.cfg.show_hud
            && !self.adjusting;
        if let Some(hwnd) = self.hwnd {
            self.hover.set_window(hwnd);
        }
        self.hover.set_enabled(enabled);
    }

    fn update_click_through(&mut self, ctx: &egui::Context) {
        let Some(hwnd) = self.hwnd else { return };
        let desired = !self.adjusting
            && !self.panel_open
            && (self.cfg.passthrough || !self.cfg.show_hud);
        if self.last_click_through != Some(desired) {
            winapi::set_click_through(hwnd, desired);
            self.last_click_through = Some(desired);
        }
        if self.last_topmost != Some(self.cfg.always_on_top) {
            winapi::set_topmost(hwnd, self.cfg.always_on_top);
            self.last_topmost = Some(self.cfg.always_on_top);
        }
        if self.adjusting {
            winapi::set_topmost(hwnd, true);
        }
        let _ = ctx;
    }

    fn apply_config(&mut self, ctx: &egui::Context) {
        self.cfg.sanitize();
        if let Some(sampler) = &self.sampler {
            sampler.set_interval(self.cfg.interval);
        }
        if !self.demo && self.last_autostart != self.cfg.autostart {
            sysinfo::set_autostart(self.cfg.autostart);
            self.last_autostart = self.cfg.autostart;
        }
        if let Some(hwnd) = self.hwnd {
            winapi::set_topmost(hwnd, self.cfg.always_on_top);
            self.last_topmost = Some(self.cfg.always_on_top);
        }
        self.last_click_through = None;
        self.update_click_through(ctx);
        if let Some(tray) = &self.tray {
            tray.sync(&self.cfg);
        }
        if !self.demo {
            self.cfg.save();
        }
        ctx.request_repaint();
    }

    fn hud_rect_points(&self, ctx: &egui::Context) -> Rect {
        let ppp = ctx.pixels_per_point();
        if let Some((left, top, right, bottom)) = self.hwnd.and_then(winapi::window_rect) {
            Rect::from_min_size(
                Pos2::new(left as f32 / ppp, top as f32 / ppp),
                Vec2::new(
                    (right - left) as f32 / ppp,
                    (bottom - top) as f32 / ppp,
                ),
            )
        } else {
            Rect::from_min_size(
                Pos2::new(100.0, 100.0),
                Vec2::new(hud::HUD_W, hud::BASE_H),
            )
        }
    }

    fn panel_target(&self, ctx: &egui::Context) -> Rect {
        let ppp = ctx.pixels_per_point();
        let area = self
            .hwnd
            .and_then(winapi::work_area)
            .unwrap_or((0, 0, 1920, 1080));
        let width = panel::MAIN_W;
        let height = panel::MAIN_H;
        Rect::from_min_size(
            Pos2::new(
                (area.0 + area.2) as f32 / 2.0 / ppp - width / 2.0,
                (area.1 + area.3) as f32 / 2.0 / ppp - height / 2.0,
            ),
            Vec2::new(width, height),
        )
    }

    fn open_panel(&mut self, ctx: &egui::Context) {
        if self.panel_open {
            return;
        }
        let target = self.panel_target(ctx);
        let hud_rect = self.hud_rect_points(ctx);
        let from = if self.cfg.show_hud {
            hud_rect
        } else {
            target
        };
        self.hud_rect = hud_rect;
        self.panel_open = true;
        self.panel_applied = None;
        self.panel_region = false;
        self.panel_anim = Some(PanelAnim {
            start: Instant::now(),
            from,
            to: target,
            opening: true,
        });
        self.hover.reset();
        self.last_click_through = None;
        self.update_click_through(ctx);
        ctx.request_repaint();
    }

    fn start_panel_close(&mut self, ctx: &egui::Context) {
        if !self.panel_open {
            return;
        }
        if self.panel_anim.is_some_and(|anim| !anim.opening) {
            return;
        }
        if self.panel_region || self.panel_anim.is_some() {
            if let Some(hwnd) = self.hwnd {
                winapi::clear_panel_surface(hwnd);
            }
            self.panel_region = false;
        }
        let ppp = ctx.pixels_per_point();
        let from = self
            .hwnd
            .and_then(winapi::window_rect)
            .map(|(left, top, right, bottom)| {
                Rect::from_min_size(
                    Pos2::new(left as f32 / ppp, top as f32 / ppp),
                    Vec2::new(
                        (right - left) as f32 / ppp,
                        (bottom - top) as f32 / ppp,
                    ),
                )
            })
            .unwrap_or_else(|| {
                self.panel_anim
                    .map(|anim| anim.progress().1)
                    .unwrap_or(self.hud_rect)
            });
        let to = self.hud_rect;
        self.panel_anim = Some(PanelAnim {
            start: Instant::now(),
            from,
            to,
            opening: false,
        });
        ctx.request_repaint();
    }

    fn finish_panel_close(&mut self, ctx: &egui::Context) {
        self.panel_open = false;
        self.panel_anim = None;
        self.panel_applied = None;
        if let Some(hwnd) = self.hwnd {
            winapi::clear_panel_surface(hwnd);
        }
        self.panel_region = false;
        self.adjusting = false;
        self.cfg.show_hud = true;
        if !self.demo {
            self.cfg.save();
        }
        self.last_click_through = None;
        self.update_click_through(ctx);
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(self.hud_rect.size()));
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(self.hud_rect.min));
        ctx.request_repaint();
    }

    fn reset_position(&mut self, ctx: &egui::Context) {
        let Some(hwnd) = self.hwnd else { return };
        let area = winapi::work_area(hwnd).unwrap_or((0, 0, 1920, 1080));
        let ppp = ctx.pixels_per_point();
        let x = area.2 - (hud::HUD_W * ppp) as i32 - 24;
        let y = area.1 + 60;
        if self.panel_open {
            self.hud_rect = Rect::from_min_size(
                Pos2::new(x as f32 / ppp, y as f32 / ppp),
                self.hud_rect.size(),
            );
        } else {
            winapi::set_position(hwnd, x, y);
        }
        self.cfg.x = Some(x);
        self.cfg.y = Some(y);
        if !self.demo {
            self.cfg.save();
        }
        self.toast = Some(("悬浮窗位置已重置".to_string(), Instant::now()));
        ctx.request_repaint();
    }

    fn quit(&mut self, ctx: &egui::Context) {
        self.panel_open = false;
        self.panel_anim = None;
        if !self.demo {
            self.history.save(true);
            self.cfg.save();
        }
        if let Some(sampler) = &self.sampler {
            sampler.stop();
        }
        self.tray = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn update_demo(&mut self, ctx: &egui::Context) {
        if !self.demo || Instant::now() < self.demo_next {
            return;
        }
        self.demo_next = Instant::now() + Duration::from_millis(1500);
        let phase = self.demo_started.elapsed().as_secs_f32();
        let metrics = demo_metrics(phase);
        self.ingest(metrics, ctx);
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn draw_hud(&mut self, ctx: &egui::Context) {
        let response = hud::draw(
            ctx,
            self.latest.as_ref(),
            &self.icons,
            &self.sparks,
            self.adjusting,
            self.cfg.passthrough && !self.adjusting,
        );
        if response.start_drag {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if response.open_settings || response.menu_pos.is_some() {
            self.open_panel(ctx);
        }
    }

    fn draw_panel(&mut self, ctx: &egui::Context) {
        if !self.panel_open {
            return;
        }
        let mut cfg = self.cfg.clone();
        let metrics = self.latest.clone();
        let toast = self
            .toast
            .as_ref()
            .filter(|(_, at)| at.elapsed() < Duration::from_secs(4))
            .map(|(message, _)| message.clone());
        let target = self.panel_target(ctx);
        let anim_rect = self.panel_anim.map(|anim| anim.progress());
        let desired = anim_rect.map(|(_, rect)| rect).unwrap_or(target);
        let desired_size = Vec2::new(
            desired.width().max(120.0),
            desired.height().max(160.0),
        );
        let applied = Rect::from_min_size(desired.min, desired_size);
        let need_resize = self.panel_applied.map_or(true, |previous| {
            (previous.min - applied.min).length() > 0.5
                || (previous.size() - applied.size()).length() > 0.5
        });
        let opening = self.panel_anim.map_or(true, |anim| anim.opening);
        let mut close_requested = false;
        if ctx.input(|input| input.viewport().close_requested()) {
            log("panel close requested by window");
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            close_requested = true;
        }
        if need_resize {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(desired_size));
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(applied.min));
            if opening {
                if let Some(hwnd) = self.hwnd {
                    winapi::set_rounded_region(
                        hwnd,
                        desired_size.x,
                        desired_size.y,
                        panel::WINDOW_RADIUS,
                    );
                }
            }
        }
        if let Some((progress, _)) = anim_rect {
            if progress >= 1.0 && self.panel_anim.is_some_and(|anim| !anim.opening) {
                self.finish_panel_close(ctx);
                return;
            }
        }
        if self.panel_anim.is_none() && !self.panel_region {
            if let Some(hwnd) = self.hwnd {
                winapi::apply_panel_surface(hwnd, self.current_alpha);
                self.panel_region = true;
            }
        }
        let result = panel::draw(
            ctx,
            &mut cfg,
            metrics.as_ref(),
            &self.history,
            &mut self.icons,
            &mut self.chart,
            toast.as_deref(),
        );
        if need_resize {
            self.panel_applied = Some(applied);
        }

        if result.changed {
            self.cfg = cfg;
            self.apply_config(ctx);
        }
        if close_requested {
            self.start_panel_close(ctx);
            return;
        }
        for action in result.actions {
            match action {
                Action::Close => {
                    log("panel closed by close button");
                    self.start_panel_close(ctx);
                }
                Action::Quit => {
                    self.quit(ctx);
                    return;
                }
                Action::ResetPosition => self.reset_position(ctx),
            }
        }
        if self.panel_anim.is_some_and(|anim| anim.opening && anim.start.elapsed().as_secs_f32() >= PANEL_ANIM) {
            self.panel_anim = None;
            ctx.request_repaint();
        }
        if self.panel_anim.is_some() || self.adjusting || toast.is_some() {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.ensure_window(ctx);
        self.ensure_tray(ctx);
        self.drain_events(ctx);

        if !self.demo {
            let snapshot = self.shared.lock().ok().and_then(|slot| slot.clone());
            if let Some(metrics) = snapshot {
                let is_new = self
                    .latest
                    .as_ref()
                    .map(|current| current.timestamp_ms != metrics.timestamp_ms)
                    .unwrap_or(true);
                if is_new {
                    self.ingest(metrics, ctx);
                }
            }
        }
        self.update_demo(ctx);
        self.update_height(ctx);
        self.update_position();
        self.update_hover();
        self.update_alpha(ctx);
        self.update_click_through(ctx);
        self.icons.poll(ctx);

        if self.auto_panel && self.demo_started.elapsed() >= Duration::from_millis(700) {
            self.auto_panel = false;
            self.open_panel(ctx);
        }

        if !self.panel_open {
            self.draw_hud(ctx);
        }
        self.draw_panel(ctx);
        if self.demo
            || self
                .toast
                .as_ref()
                .is_some_and(|(_, at)| at.elapsed() < Duration::from_secs(4))
        {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }
}

fn install_visuals(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(Color32::from_rgb(219, 227, 240));
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.window_fill = Color32::TRANSPARENT;
    visuals.faint_bg_color = Color32::from_rgba_unmultiplied(255, 255, 255, 6);
    visuals.extreme_bg_color = Color32::from_rgb(18, 23, 32);
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(52, 211, 153, 80);
    visuals.widgets.inactive.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 22);
    visuals.widgets.hovered.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 38);
    visuals.widgets.active.bg_fill = Color32::from_rgba_unmultiplied(52, 211, 153, 60);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, Color32::from_rgb(195, 204, 219));
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, Color32::from_rgb(195, 204, 219));
    let mut style = (*ctx.style()).clone();
    style.visuals = visuals;
    style.spacing.slider_width = 120.0;
    style.spacing.item_spacing = Vec2::new(6.0, 6.0);
    ctx.set_style(style);
}

fn log(message: &str) {
    let path = sysinfo::data_dir().join("app.log");
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        use std::io::Write;
        let _ = writeln!(file, "{message}");
    }
}

pub fn demo_metrics(phase: f32) -> Metrics {
    let wave = |offset: f32| ((phase * 0.45 + offset).sin() * 0.5 + 0.5) as f32;
    let cores = 20;
    let per_core: Vec<f32> = (0..cores)
        .map(|index| {
            let base = 8.0 + wave(index as f32 * 0.7) * 34.0;
            let spike = if index == 8 { 72.0 } else if index == 13 { 34.0 } else { 0.0 };
            (base + spike).min(99.0)
        })
        .collect();
    let cpu = 29.0 + wave(0.0) * 14.0;
    let mem_total = 68_420_000_000u64;
    let mem_used = (34.2 + wave(1.2) * 5.0) as u64 * 1024 * 1024 * 1024;
    let apps = vec![
        app("chrome", 13.4 + wave(0.2) * 4.0, 5_350_000_000, 14.2, 1_450_000),
        app("ChatGPT", 4.6 + wave(0.8) * 2.0, 1_020_000_000, 8.4, 620_000),
        app("code", 3.8 + wave(1.5) * 2.2, 2_280_000_000, 3.2, 380_000),
        app("Codex", 2.2 + wave(2.2) * 1.4, 780_000_000, 1.1, 210_000),
        app("msedge", 2.0 + wave(2.7) * 1.0, 620_000_000, 2.4, 190_000),
        app("steam", 1.4 + wave(3.1) * 0.8, 510_000_000, 22.6, 460_000),
        app("explorer", 1.1 + wave(3.6) * 0.6, 320_000_000, 1.8, 90_000),
        app("dwm", 0.9 + wave(4.0) * 0.4, 410_000_000, 6.2, 60_000),
        app("windowsterminal", 0.7 + wave(4.4) * 0.3, 250_000_000, 0.6, 40_000),
        app("discord", 0.6 + wave(4.8) * 0.3, 370_000_000, 2.6, 30_000),
        app("cloudmusic", 0.5 + wave(5.2) * 0.2, 290_000_000, 0.8, 20_000),
        app("notepad", 0.3 + wave(5.6) * 0.2, 120_000_000, 0.2, 10_000),
    ];
    let disks = vec![
        disk("C:", 512_000_000_000, 148_000_000_000, 2.0 + wave(0.1) * 3.0, 16_000.0, 5_800_000.0, 0.03),
        disk("D:", 1_000_000_000_000, 534_000_000_000, 0.4 + wave(0.6) * 1.2, 2_000.0, 120_000.0, 0.01),
        disk("E:", 2_000_000_000_000, 1_286_000_000_000, 11.0 + wave(1.1) * 9.0, 1_200_000.0, 2_400_000.0, 0.08),
        disk("F:", 512_000_000_000, 62_000_000_000, 72.0 + wave(1.8) * 24.0, 84_000_000.0, 36_000_000.0, 1.9),
        disk("G:", 120_000_000_000, 18_000_000_000, 38.0 + wave(2.5) * 18.0, 12_000_000.0, 42_000_000.0, 0.7),
    ];
    Metrics {
        cpu_model: "Intel Core i7-12700H".to_string(),
        cpu,
        cores,
        per_core,
        mem_total,
        mem_used,
        gpu_fallback: 0.0,
        gpu: Some(GpuInfo {
            name: "NVIDIA GeForce RTX 3060 Laptop GPU".to_string(),
            util: 31.0 + wave(0.4) * 9.0,
            used_mb: 1834,
            total_mb: 12288,
        }),
        disks,
        apps,
        mem_hw: Some(MemHw {
            count: 2,
            speed: 3200,
            mem_type: 26,
        }),
        timestamp_ms: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_millis() as u64)
            .unwrap_or(0),
        sample_ms: 3,
    }
}

fn app(name: &str, cpu: f32, mem: u64, gpu: f32, io: u64) -> AppEntry {
    AppEntry {
        name: name.to_string(),
        cpu,
        mem,
        gpu,
        io: io as f64,
        io_read: io as f64 * 0.4,
        io_write: io as f64 * 0.6,
        pid: 1000 + name.len() as u32,
    }
}

fn disk(
    name: &str,
    total: u64,
    free: u64,
    load: f32,
    read: f64,
    write: f64,
    queue: f32,
) -> DiskStat {
    DiskStat {
        name: name.to_string(),
        total,
        free,
        load,
        read,
        write,
        queue,
    }
}

