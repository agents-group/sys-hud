use crate::config::{Config, INTERVALS};
use crate::history::{now_secs, DiskHistory, HistoryPoint};
use crate::hud::{self, draw_app_icon, elide, text};
use crate::icons::Icons;
use crate::model::{AppEntry, Metrics};
use crate::theme::{self, DIM, DIM_SOFT, TEXT, TEXT_SOFT};
use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Painter, Pos2, Rect, Sense, Stroke, Vec2,
};

pub const MAIN_W: f32 = 1000.0;
pub const MAIN_H: f32 = 700.0;
const PANE_X: f32 = 20.0;
const PANE_W: f32 = 232.0;
const BODY_TOP: f32 = 58.0;
const PANE_H: f32 = MAIN_H - BODY_TOP - 16.0;
const DASH_X: f32 = PANE_X + PANE_W + 16.0;
const DASH_W: f32 = MAIN_W - DASH_X - 20.0;
const CARD_GAP: f32 = 12.0;
const CARD_H: f32 = 300.0;
const DISK_TOP: f32 = 340.0;
const DISK_H: f32 = MAIN_H - BODY_TOP - 16.0 - DISK_TOP;
const DISK_COLORS: [Color32; 6] = [
    Color32::from_rgb(110, 168, 255),
    Color32::from_rgb(79, 209, 197),
    Color32::from_rgb(246, 193, 119),
    Color32::from_rgb(192, 132, 252),
    Color32::from_rgb(244, 114, 182),
    Color32::from_rgb(148, 163, 184),
];

#[derive(Clone, Debug)]
pub enum Action {
    Close,
    Quit,
    ResetPosition,
    ToggleAdjust,
}

#[derive(Default)]
pub struct PanelResult {
    pub changed: bool,
    pub actions: Vec<Action>,
}

pub fn draw(
    ctx: &egui::Context,
    cfg: &mut Config,
    metrics: Option<&Metrics>,
    history: &DiskHistory,
    icons: &mut Icons,
    adjusting: bool,
    toast: Option<&str>,
) -> PanelResult {
    let mut result = PanelResult::default();
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            let painter = ui.painter().clone();
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(MAIN_W, MAIN_H));
            draw_background(&painter, screen);
            draw_header(ui, &painter, &mut result);
            draw_pane(ui, &painter, cfg, adjusting, toast, &mut result);
            draw_dashboard(ctx, &painter, cfg, metrics, history, icons);
        });
    result
}

fn draw_background(painter: &Painter, screen: Rect) {
    let card = screen.shrink(8.0);
    for index in (1..=12).rev() {
        let alpha = (4.0 + 12.0 * (1.0 - index as f32 / 12.0)) as u8;
        painter.rect_filled(
            card.expand(index as f32 * 0.9),
            egui::CornerRadius::same((18 + index) as u8),
            Color32::from_rgba_unmultiplied(0, 0, 0, alpha),
        );
    }
    hud::gradient_rrect(
        painter,
        card,
        18.0,
        Color32::from_rgb(24, 29, 39),
        Color32::from_rgb(12, 15, 21),
        false,
    );
    let clipped = painter.with_clip_rect(card);
    hud::radial_glow(
        &clipped,
        Pos2::new(card.right() - 70.0, card.top() + 10.0),
        520.0,
        Color32::from_rgba_unmultiplied(96, 128, 255, 18),
    );
    painter.rect_stroke(
        card,
        egui::CornerRadius::same(18),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 20)),
        egui::StrokeKind::Inside,
    );
}

fn draw_header(ui: &mut egui::Ui, painter: &Painter, result: &mut PanelResult) {
    painter.circle_filled(Pos2::new(32.0, 30.0), 9.0, Color32::from_rgba_unmultiplied(110, 168, 255, 32));
    painter.circle_filled(Pos2::new(32.0, 30.0), 4.5, theme::CPU_TAG);
    text(
        painter,
        Pos2::new(48.0, 29.0),
        Align2::LEFT_CENTER,
        "SysHUD",
        17.0,
        TEXT,
    );
    text(
        painter,
        Pos2::new(118.0, 30.5),
        Align2::LEFT_CENTER,
        "硬件监控中心",
        9.5,
        DIM,
    );
    text(
        painter,
        Pos2::new(48.0, 45.0),
        Align2::LEFT_CENTER,
        "原生 Rust 重构 · 常驻内存与采样开销大幅降低",
        8.4,
        Color32::from_rgb(96, 107, 126),
    );

    let drag_rect = Rect::from_min_size(Pos2::new(8.0, 8.0), Vec2::new(MAIN_W - 70.0, 52.0));
    let drag = ui.interact(drag_rect, ui.id().with("panel-drag"), Sense::click_and_drag());
    if drag.drag_started() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }

    let close = Rect::from_min_size(Pos2::new(MAIN_W - 46.0, 14.0), Vec2::new(28.0, 28.0));
    let response = ui.interact(close, ui.id().with("close"), Sense::click());
    if response.hovered() {
        painter.rect_filled(close, egui::CornerRadius::same(7), Color32::from_rgba_unmultiplied(255, 255, 255, 20));
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let color = if response.hovered() { Color32::WHITE } else { Color32::from_rgb(141, 153, 173) };
    painter.line_segment(
        [Pos2::new(close.left() + 9.0, close.top() + 9.0), Pos2::new(close.right() - 9.0, close.bottom() - 9.0)],
        Stroke::new(1.2, color),
    );
    painter.line_segment(
        [Pos2::new(close.right() - 9.0, close.top() + 9.0), Pos2::new(close.left() + 9.0, close.bottom() - 9.0)],
        Stroke::new(1.2, color),
    );
    if response.clicked() {
        result.actions.push(Action::Close);
    }
}

fn draw_pane(
    ui: &mut egui::Ui,
    painter: &Painter,
    cfg: &mut Config,
    adjusting: bool,
    toast: Option<&str>,
    result: &mut PanelResult,
) {
    let pane = Rect::from_min_size(Pos2::new(PANE_X, BODY_TOP), Vec2::new(PANE_W, PANE_H));
    painter.rect_filled(pane, egui::CornerRadius::same(12), Color32::from_rgba_unmultiplied(255, 255, 255, 6));
    painter.rect_stroke(
        pane,
        egui::CornerRadius::same(12),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 16)),
        egui::StrokeKind::Inside,
    );
    let inner_left = pane.left() + 16.0;
    let inner_right = pane.right() - 16.0;
    let inner_w = inner_right - inner_left;

    section_label(painter, Pos2::new(inner_left, 80.0), "显示");
    if toggle_row(ui, painter, Rect::from_min_size(Pos2::new(inner_left, 96.0), Vec2::new(inner_w, 26.0)), "显示悬浮窗", cfg.show_hud, true) {
        cfg.show_hud = !cfg.show_hud;
        result.changed = true;
    }
    if toggle_row(ui, painter, Rect::from_min_size(Pos2::new(inner_left, 130.0), Vec2::new(inner_w, 26.0)), "穿透模式", cfg.passthrough, true) {
        cfg.passthrough = !cfg.passthrough;
        result.changed = true;
    }
    let adjust_enabled = cfg.passthrough;
    if button(
        ui,
        painter,
        Rect::from_min_size(Pos2::new(inner_left, 164.0), Vec2::new(inner_w, 28.0)),
        if adjusting { "完成调整" } else { "调整悬浮窗位置" },
        adjust_enabled,
        false,
    ) {
        result.actions.push(Action::ToggleAdjust);
    }
    text(
        painter,
        Pos2::new(inner_left, 202.0),
        Align2::LEFT_CENTER,
        if adjusting {
            "已临时关闭穿透，拖动 mini 面板"
        } else {
            "穿透时悬停变淡，可通过托盘唤起"
        },
        8.0,
        Color32::from_rgb(111, 122, 141),
    );
    if toggle_row(ui, painter, Rect::from_min_size(Pos2::new(inner_left, 224.0), Vec2::new(inner_w, 26.0)), "总在最前", cfg.always_on_top, true) {
        cfg.always_on_top = !cfg.always_on_top;
        result.changed = true;
    }

    separator(painter, inner_left, inner_right, 266.0);
    section_label(painter, Pos2::new(inner_left, 284.0), "采样");
    text(
        painter,
        Pos2::new(inner_left, 304.0),
        Align2::LEFT_CENTER,
        "刷新频率",
        9.2,
        TEXT_SOFT,
    );
    if let Some(value) = segmented(
        ui,
        painter,
        Rect::from_min_size(Pos2::new(inner_left, 316.0), Vec2::new(inner_w, 28.0)),
        cfg.interval,
    ) {
        cfg.interval = value;
        result.changed = true;
    }
    text(
        painter,
        Pos2::new(inner_left, 356.0),
        Align2::LEFT_CENTER,
        "高频刷新只影响采样线程，UI 仅在数据变化时重绘",
        7.8,
        Color32::from_rgb(96, 107, 126),
    );

    separator(painter, inner_left, inner_right, 382.0);
    section_label(painter, Pos2::new(inner_left, 400.0), "外观");
    let mut opacity = cfg.opacity * 100.0;
    text(painter, Pos2::new(inner_left, 424.0), Align2::LEFT_CENTER, "整体透明度", 9.2, TEXT_SOFT);
    let slider = ui.put(
        Rect::from_min_size(Pos2::new(inner_left, 436.0), Vec2::new(inner_w, 22.0)),
        egui::Slider::new(&mut opacity, 50.0..=100.0).suffix("%").show_value(true),
    );
    if slider.changed() {
        cfg.opacity = opacity / 100.0;
        result.changed = true;
    }
    let mut hover = cfg.hover_opacity * 100.0;
    text(painter, Pos2::new(inner_left, 474.0), Align2::LEFT_CENTER, "悬停透明度", 9.2, TEXT_SOFT);
    let slider = ui.put(
        Rect::from_min_size(Pos2::new(inner_left, 486.0), Vec2::new(inner_w, 22.0)),
        egui::Slider::new(&mut hover, 4.0..=60.0).suffix("%").show_value(true),
    );
    if slider.changed() {
        cfg.hover_opacity = hover / 100.0;
        result.changed = true;
    }

    separator(painter, inner_left, inner_right, 526.0);
    section_label(painter, Pos2::new(inner_left, 544.0), "系统");
    if toggle_row(ui, painter, Rect::from_min_size(Pos2::new(inner_left, 560.0), Vec2::new(inner_w, 26.0)), "开机自启", cfg.autostart, true) {
        cfg.autostart = !cfg.autostart;
        result.changed = true;
    }
    if button(
        ui,
        painter,
        Rect::from_min_size(Pos2::new(inner_left, 594.0), Vec2::new(inner_w, 26.0)),
        "重置悬浮窗位置",
        true,
        false,
    ) {
        result.actions.push(Action::ResetPosition);
    }
    if button(
        ui,
        painter,
        Rect::from_min_size(Pos2::new(inner_left, 630.0), Vec2::new(inner_w, 28.0)),
        "退出 SysHUD",
        true,
        true,
    ) {
        result.actions.push(Action::Quit);
    }

    if let Some(message) = toast {
        let rect = Rect::from_min_size(Pos2::new(inner_left, 664.0), Vec2::new(inner_w, 14.0));
        painter.rect_filled(rect, egui::CornerRadius::same(4), Color32::from_rgba_unmultiplied(52, 211, 153, 22));
        text(
            painter,
            Pos2::new(inner_left + inner_w / 2.0, rect.center().y),
            Align2::CENTER_CENTER,
            message,
            7.6,
            theme::GREEN_TONE,
        );
    } else {
        text(
            painter,
            Pos2::new(inner_left, 668.0),
            Align2::LEFT_CENTER,
            "v0.1.0 · 数据保存在 %APPDATA%\\SysHUD-Rust",
            7.2,
            Color32::from_rgb(83, 94, 113),
        );
    }
}

fn draw_dashboard(
    ctx: &egui::Context,
    painter: &Painter,
    cfg: &Config,
    metrics: Option<&Metrics>,
    history: &DiskHistory,
    icons: &mut Icons,
) {
    text(painter, Pos2::new(DASH_X, 71.0), Align2::LEFT_CENTER, "实时监控", 10.0, Color32::from_rgb(226, 233, 244));
    text(
        painter,
        Pos2::new(DASH_X + 68.0, 71.5),
        Align2::LEFT_CENTER,
        "CPU / GPU / 内存 Top 10 · 磁盘 7 天",
        8.0,
        Color32::from_rgb(96, 107, 126),
    );
    let sample = metrics.map(|metrics| metrics.sample_ms).unwrap_or(0);
    let right = format!(
        "{} ms 采样 · {:.1}s 刷新",
        sample,
        cfg.interval as f32 / 1000.0
    );
    text(painter, Pos2::new(DASH_X + DASH_W, 71.0), Align2::RIGHT_CENTER, &right, 8.0, Color32::from_rgb(111, 122, 141));

    let width = (DASH_W - CARD_GAP * 2.0) / 3.0;
    for (index, kind) in ["cpu", "gpu", "mem"].iter().enumerate() {
        let rect = Rect::from_min_size(
            Pos2::new(DASH_X + index as f32 * (width + CARD_GAP), 86.0),
            Vec2::new(width, CARD_H),
        );
        draw_metric_card(painter, rect, kind, metrics, icons);
    }
    draw_disk_card(
        painter,
        Rect::from_min_size(
            Pos2::new(DASH_X, BODY_TOP + DISK_TOP),
            Vec2::new(DASH_W, DISK_H),
        ),
        metrics,
        history,
        icons,
        ctx,
    );
}

fn card_base(painter: &Painter, rect: Rect) {
    painter.rect_filled(rect, egui::CornerRadius::same(12), Color32::from_rgba_unmultiplied(255, 255, 255, 6));
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(12),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 16)),
        egui::StrokeKind::Inside,
    );
}

fn draw_metric_card(
    painter: &Painter,
    rect: Rect,
    kind: &str,
    metrics: Option<&Metrics>,
    icons: &mut Icons,
) {
    card_base(painter, rect);
    let pad = 13.0;
    let accent = match kind {
        "cpu" => theme::CPU_TAG,
        "gpu" => theme::GPU_TAG,
        _ => theme::MEM_TAG,
    };
    let title = match kind {
        "cpu" => "CPU",
        "gpu" => "GPU",
        _ => "内存",
    };
    text(
        painter,
        Pos2::new(rect.left() + pad, rect.top() + 19.0),
        Align2::LEFT_CENTER,
        title,
        9.2,
        accent,
    );

    let pct = metrics.map(|metrics| metrics.pct_for(kind));
    let tone = pct
        .map(|pct| theme::state_for(kind, pct).tone())
        .unwrap_or(DIM);
    let value = pct.map(theme::fmt_pct).unwrap_or_else(|| "--".to_string());
    let unit_w = painter
        .layout_no_wrap("%".to_string(), FontId::proportional(9.4), TEXT)
        .size()
        .x;
    text(
        painter,
        Pos2::new(rect.right() - pad - unit_w - 2.0, rect.top() + 18.0),
        Align2::RIGHT_CENTER,
        &value,
        19.0,
        tone,
    );
    if pct.is_some() {
        text(
            painter,
            Pos2::new(rect.right() - pad - unit_w, rect.top() + 18.0),
            Align2::LEFT_CENTER,
            "%",
            9.4,
            DIM,
        );
    }

    let bar = Rect::from_min_size(
        Pos2::new(rect.left() + pad, rect.top() + 42.0),
        Vec2::new(rect.width() - pad * 2.0, 4.0),
    );
    painter.rect_filled(bar, egui::CornerRadius::same(2), Color32::from_rgba_unmultiplied(255, 255, 255, 18));
    if let Some(pct) = pct.filter(|pct| *pct > 0.0) {
        let (c1, c2, _) = theme::state_for(kind, pct).colors();
        let fill = Rect::from_min_size(
            bar.min,
            Vec2::new((bar.width() * theme::clamp_pct(pct) / 100.0).max(2.0), bar.height()),
        );
        hud::gradient_rrect(painter, fill, 2.0, c1, c2, true);
    }

    draw_metric_caption(painter, rect, kind, metrics);

    let row_top = rect.top() + 82.0;
    text(
        painter,
        Pos2::new(rect.right() - pad, row_top - 8.0),
        Align2::RIGHT_CENTER,
        "TOP 10",
        7.6,
        Color32::from_rgb(83, 94, 113),
    );
    let items: Vec<&AppEntry> = metrics
        .map(|metrics| metrics.top(kind, 10))
        .unwrap_or_default();
    if items.is_empty() {
        text(
            painter,
            Pos2::new(rect.left() + pad, row_top + 12.0),
            Align2::LEFT_CENTER,
            "暂无数据",
            8.2,
            Color32::from_rgba_unmultiplied(255, 255, 255, 60),
        );
        return;
    }
    for (rank, app) in items.iter().enumerate() {
        let y = row_top + rank as f32 * 18.4;
        text(
            painter,
            Pos2::new(rect.left() + pad, y + 7.0),
            Align2::LEFT_CENTER,
            &(rank + 1).to_string(),
            7.4,
            if rank == 0 { accent } else { Color32::from_rgb(93, 104, 123) },
        );
        let icon_rect = Rect::from_min_size(Pos2::new(rect.left() + pad + 15.0, y + 2.0), Vec2::new(13.0, 13.0));
        draw_app_icon(painter, icons, app, icon_rect);
        let value_text = match kind {
            "mem" => format!("{:.2} GB", app.mem as f64 / 1024.0 / 1024.0 / 1024.0),
            "gpu" => format!("{:.1}%", app.gpu),
            _ => format!("{:.1}%", app.cpu),
        };
        text(
            painter,
            Pos2::new(rect.right() - pad, y + 7.0),
            Align2::RIGHT_CENTER,
            &value_text,
            7.8,
            Color32::from_rgb(132, 144, 166),
        );
        let name = theme::nice_name(&app.name);
        text(
            painter,
            Pos2::new(rect.left() + pad + 32.0, y + 7.0),
            Align2::LEFT_CENTER,
            &elide(painter, &name, 8.2, rect.width() - pad * 2.0 - 88.0),
            8.2,
            TEXT_SOFT,
        );
    }
    if items.len() < 10 {
        let note_top = row_top + items.len() as f32 * 18.4 + 3.0;
        painter.line_segment(
            [Pos2::new(rect.left() + pad, note_top), Pos2::new(rect.right() - pad, note_top)],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 14)),
        );
        text(
            painter,
            Pos2::new(rect.left() + pad, note_top + 10.0),
            Align2::LEFT_CENTER,
            if kind == "gpu" { "其余进程无 GPU 活动" } else { "其余进程低于显示阈值" },
            7.6,
            Color32::from_rgba_unmultiplied(255, 255, 255, 55),
        );
    }
}

fn draw_metric_caption(painter: &Painter, rect: Rect, kind: &str, metrics: Option<&Metrics>) {
    let pad = 13.0;
    let top = rect.top() + 57.0;
    let inner = rect.width() - pad * 2.0;
    let Some(metrics) = metrics else {
        return;
    };
    match kind {
        "cpu" => {
            let count = metrics.per_core.len();
            let strip = if count > 0 {
                (96.0 / count as f32).min(4.2) * count as f32 - 1.2
            } else {
                0.0
            };
            let left_w = (inner - strip - 10.0).max(30.0);
            text(
                painter,
                Pos2::new(rect.left() + pad, top),
                Align2::LEFT_CENTER,
                &elide(painter, &metrics.cpu_model, 7.6, left_w),
                7.6,
                DIM_SOFT,
            );
            if count > 0 {
                let pitch = (96.0 / count as f32).min(4.2);
                let bar_w = (pitch - 1.2).max(1.4);
                let left = rect.right() - pad - strip;
                for (index, value) in metrics.per_core.iter().enumerate() {
                    let value = theme::clamp_pct(*value);
                    let color = if value >= 95.0 {
                        theme::CORE_RED
                    } else if value >= 80.0 {
                        theme::CORE_AMBER
                    } else {
                        theme::CORE_GREEN
                    };
                    painter.rect_filled(
                        Rect::from_min_size(
                            Pos2::new(left + index as f32 * pitch, top - 5.0),
                            Vec2::new(bar_w, 11.0),
                        ),
                        egui::CornerRadius::same(1),
                        color,
                    );
                }
            } else {
                text(
                    painter,
                    Pos2::new(rect.right() - pad, top),
                    Align2::RIGHT_CENTER,
                    &format!("{} 线程", metrics.cores),
                    7.6,
                    DIM_SOFT,
                );
            }
        }
        "gpu" => {
            let (name, right) = match &metrics.gpu {
                Some(gpu) => {
                    let name = theme::shorten_gpu_name(&gpu.name);
                    let right = if gpu.total_mb > 0 {
                        format!(
                            "显存 {:.1}/{:.1}G",
                            (gpu.total_mb.saturating_sub(gpu.used_mb)) as f64 / 1024.0,
                            gpu.total_mb as f64 / 1024.0
                        )
                    } else {
                        String::new()
                    };
                    (name, right)
                }
                None => ("GPU".to_string(), String::new()),
            };
            pair(painter, rect, pad, &name, &right);
        }
        _ => {
            let free = metrics.mem_total.saturating_sub(metrics.mem_used);
            let left = format!(
                "可用 {:.1}G/{:.1}G",
                free as f64 / 1024.0 / 1024.0 / 1024.0,
                metrics.mem_total as f64 / 1024.0 / 1024.0 / 1024.0
            );
            let right = metrics
                .mem_hw
                .as_ref()
                .map(|hw| {
                    let kind = theme::mem_type_name(hw.mem_type);
                    if hw.speed > 0 && hw.count > 0 {
                        if kind == "内存" {
                            format!("{}MHz ×{}", hw.speed, hw.count)
                        } else {
                            format!("{kind} {} ×{}", hw.speed, hw.count)
                        }
                    } else if hw.speed > 0 {
                        format!("{}MHz", hw.speed)
                    } else if hw.count > 0 {
                        format!("{} 根", hw.count)
                    } else {
                        String::new()
                    }
                })
                .unwrap_or_default();
            pair(painter, rect, pad, &left, &right);
        }
    }
}

fn pair(painter: &Painter, rect: Rect, pad: f32, left: &str, right: &str) {
    let top = rect.top() + 57.0;
    let inner = rect.width() - pad * 2.0;
    let right_w = if right.is_empty() {
        0.0
    } else {
        painter
            .layout_no_wrap(right.to_string(), FontId::proportional(7.6), TEXT)
            .size()
            .x
            .min(inner * 0.62)
    };
    let left_w = (inner - right_w - 8.0).max(24.0);
    text(
        painter,
        Pos2::new(rect.left() + pad, top),
        Align2::LEFT_CENTER,
        &elide(painter, left, 7.6, left_w),
        7.6,
        DIM_SOFT,
    );
    if !right.is_empty() {
        text(
            painter,
            Pos2::new(rect.right() - pad, top),
            Align2::RIGHT_CENTER,
            &elide(painter, right, 7.6, right_w),
            7.6,
            Color32::from_rgb(93, 104, 123),
        );
    }
}

fn draw_disk_card(
    painter: &Painter,
    rect: Rect,
    metrics: Option<&Metrics>,
    history: &DiskHistory,
    icons: &mut Icons,
    ctx: &egui::Context,
) {
    card_base(painter, rect);
    let pad = 16.0;
    text(
        painter,
        Pos2::new(rect.left() + pad, rect.top() + 18.0),
        Align2::LEFT_CENTER,
        "磁盘",
        9.0,
        Color32::from_rgb(226, 233, 244),
    );

    let series = history.series();
    let filled = series.iter().filter(|row| row.load.is_some()).count();
    let peak = series
        .iter()
        .filter_map(|row| row.load)
        .fold(0.0f32, f32::max);
    let summary = if filled == 0 {
        "开始记录中".to_string()
    } else if filled == 1 {
        format!("刚开始记录 · 峰值 {peak:.0}%")
    } else if filled < 48 {
        format!("已记录 {:.1} 小时 · 峰值 {peak:.0}%", filled as f32 * 0.5)
    } else {
        format!("近 7 天 · 峰值 {peak:.0}%")
    };
    text(
        painter,
        Pos2::new(rect.right() - pad, rect.top() + 18.0),
        Align2::RIGHT_CENTER,
        &summary,
        7.6,
        Color32::from_rgb(111, 122, 141),
    );

    let names: Vec<String> = metrics
        .map(|metrics| {
            metrics
                .disks
                .iter()
                .take(6)
                .map(|disk| disk.name.clone())
                .collect()
        })
        .unwrap_or_default();
    let by_name = |name: &str| {
        metrics.and_then(|metrics| metrics.disks.iter().find(|disk| disk.name == name))
    };
    let inner = rect.width() - pad * 2.0;
    let gap = 16.0;
    let col_w = (inner - gap) / 2.0;
    for (index, name) in names.iter().enumerate() {
        let col = index % 2;
        let row = index / 2;
        let x = rect.left() + pad + col as f32 * (col_w + gap);
        let y = rect.top() + 40.0 + row as f32 * 18.0;
        let color = DISK_COLORS[index % DISK_COLORS.len()];
        text(
            painter,
            Pos2::new(x, y),
            Align2::LEFT_CENTER,
            name,
            7.4,
            color,
        );
        if let Some(disk) = by_name(name) {
            let used = Metrics::disk_used_pct(disk);
            let state = theme::state_for("disk", used);
            let bar = Rect::from_min_size(
                Pos2::new(x + 19.0, y - 2.5),
                Vec2::new((col_w * 0.32).max(48.0), 5.0),
            );
            painter.rect_filled(bar, egui::CornerRadius::same(3), Color32::from_rgba_unmultiplied(255, 255, 255, 20));
            if used > 0.0 {
                let (c1, c2, _) = state.colors();
                let fill = Rect::from_min_size(
                    bar.min,
                    Vec2::new((bar.width() * used / 100.0).max(1.5), bar.height()),
                );
                hud::gradient_rrect(painter, fill, 2.5, c1, c2, true);
            }
            text(
                painter,
                Pos2::new(bar.right() + 6.0, y),
                Align2::LEFT_CENTER,
                &format!("{used:.0}%"),
                7.4,
                state.tone(),
            );
            text(
                painter,
                Pos2::new(bar.right() + 42.0, y),
                Align2::LEFT_CENTER,
                &format!(
                    "余 {}G/{}G",
                    disk.free / 1024 / 1024 / 1024,
                    disk.total / 1024 / 1024 / 1024
                ),
                7.4,
                Color32::from_rgb(124, 135, 155),
            );
            let load = theme::clamp_pct(disk.load);
            text(
                painter,
                Pos2::new(x + col_w, y),
                Align2::RIGHT_CENTER,
                &format!("负载 {load:.0}%"),
                7.4,
                if load >= 60.0 {
                    theme::state_for("disk", load).tone()
                } else {
                    Color32::from_rgb(113, 124, 143)
                },
            );
        } else {
            text(
                painter,
                Pos2::new(x + 60.0, y),
                Align2::LEFT_CENTER,
                "无容量数据",
                7.4,
                Color32::from_rgb(124, 135, 155),
            );
        }
    }

    let chart = Rect::from_min_size(
        Pos2::new(rect.left() + pad, rect.top() + 92.0),
        Vec2::new(inner, 74.0),
    );
    draw_chart(painter, chart, &names, history, &series);

    let peaks = history.peaks(3, 80.0);
    draw_peaks(painter, rect, pad, &peaks, icons, ctx);
}

fn draw_chart(
    painter: &Painter,
    chart: Rect,
    names: &[String],
    history: &DiskHistory,
    series: &[HistoryPoint],
) {
    painter.line_segment(
        [Pos2::new(chart.left(), chart.bottom()), Pos2::new(chart.right(), chart.bottom())],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 16)),
    );
    for fraction in [0.5f32, 1.0] {
        let y = chart.bottom() - chart.height() * fraction;
        painter.line_segment(
            [Pos2::new(chart.left(), y), Pos2::new(chart.right(), y)],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 10)),
        );
    }
    let threshold = chart.bottom() - chart.height() * 0.8;
    painter.line_segment(
        [Pos2::new(chart.left(), threshold), Pos2::new(chart.right(), threshold)],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(180, 105, 110, 80)),
    );
    text(
        painter,
        Pos2::new(chart.right(), threshold - 7.0),
        Align2::RIGHT_CENTER,
        "80%",
        7.0,
        Color32::from_rgba_unmultiplied(180, 105, 110, 150),
    );

    let count = series.len().max(1);
    let pitch = chart.width() / count as f32;
    if series.iter().filter(|row| row.load.is_some()).count() < 6 {
        text(
            painter,
            Pos2::new(chart.center().x, chart.center().y),
            Align2::CENTER_CENTER,
            "磁盘负载历史积累中 · 30 分钟一个采样点，最长保留 7 天",
            7.4,
            Color32::from_rgba_unmultiplied(255, 255, 255, 92),
        );
    }
    if names.is_empty() {
        return;
    }

    let first_ts = series.first().map(|row| row.ts).unwrap_or(0);
    let step = if series.len() > 1 {
        series[1].ts - first_ts
    } else {
        1
    };
    for (index, name) in names.iter().enumerate() {
        let rows = history.series_for(name);
        let color = DISK_COLORS[index % DISK_COLORS.len()];
        let mut points: Vec<Pos2> = Vec::new();
        for (row_index, row) in rows.iter().enumerate() {
            let Some(load) = row.load else {
                if points.len() > 1 {
                    painter.add(egui::Shape::line(
                        points.clone(),
                        Stroke::new(1.5, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 215)),
                    ));
                }
                points.clear();
                continue;
            };
            let x = chart.left() + row_index as f32 * pitch + pitch / 2.0;
            let y = chart.bottom() - chart.height() * theme::clamp_pct(load) / 100.0;
            points.push(Pos2::new(x, y));
        }
        if points.len() > 1 {
            painter.add(egui::Shape::line(
                points.clone(),
                Stroke::new(1.5, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 215)),
            ));
        }
        if let Some(last) = points.last() {
            painter.circle_filled(*last, 1.8, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 225));
        }
    }

    for peak in history.peaks(3, 80.0) {
        if step == 0 {
            continue;
        }
        let index = ((peak.ts - first_ts) / step).max(0) as usize;
        if index >= series.len() {
            continue;
        }
        let x = chart.left() + index as f32 * pitch + pitch / 2.0;
        let Some(load) = peak.load else { continue };
        let y = chart.bottom() - chart.height() * theme::clamp_pct(load) / 100.0;
        painter.line_segment(
            [Pos2::new(x, y), Pos2::new(x, chart.bottom())],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
        );
        painter.circle_filled(Pos2::new(x, y), 2.6, Color32::from_rgb(251, 113, 133));
    }

    let count_last = series.len().saturating_sub(1) as f32;
    for (fraction, label) in [(0.0, "7 天前"), (0.5, "3 天前"), (1.0, "现在")] {
        let x = chart.left() + count_last * pitch * fraction;
        let align = if fraction >= 1.0 {
            Align2::RIGHT_CENTER
        } else if fraction <= 0.0 {
            Align2::LEFT_CENTER
        } else {
            Align2::CENTER_CENTER
        };
        text(
            painter,
            Pos2::new(x, chart.bottom() + 11.0),
            align,
            label,
            7.2,
            Color32::from_rgb(98, 109, 129),
        );
    }
}

fn draw_peaks(
    painter: &Painter,
    rect: Rect,
    pad: f32,
    peaks: &[HistoryPoint],
    icons: &mut Icons,
    ctx: &egui::Context,
) {
    let label_top = rect.top() + 196.0;
    text(
        painter,
        Pos2::new(rect.left() + pad, label_top),
        Align2::LEFT_CENTER,
        "高负载归因",
        7.6,
        Color32::from_rgb(150, 160, 178),
    );
    text(
        painter,
        Pos2::new(rect.left() + pad + 66.0, label_top),
        Align2::LEFT_CENTER,
        "峰值时进程 IO 最高 + 盘读写队列 · ≥80%",
        7.2,
        Color32::from_rgb(83, 94, 113),
    );
    if peaks.is_empty() {
        text(
            painter,
            Pos2::new(rect.left() + pad, label_top + 22.0),
            Align2::LEFT_CENTER,
            "暂无 ≥80% 的磁盘高负载记录",
            7.6,
            Color32::from_rgba_unmultiplied(255, 255, 255, 60),
        );
        return;
    }
    if !peaks.is_empty() {
        let entries: Vec<AppEntry> = peaks
            .iter()
            .filter(|row| !row.app.is_empty())
            .map(|row| AppEntry {
                name: row.app.clone(),
                pid: row.pid,
                ..Default::default()
            })
            .collect();
        icons.resolve(ctx, entries.iter());
    }
    let inner = rect.width() - pad * 2.0;
    for (index, row) in peaks.iter().enumerate() {
        let top = label_top + 22.0 + index as f32 * 22.0;
        let disk_index = row
            .disk
            .chars()
            .next()
            .map(|ch| ch as usize % DISK_COLORS.len())
            .unwrap_or(0);
        let color = DISK_COLORS[disk_index];
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(rect.left() + pad, top + 3.0), Vec2::new(2.5, 14.0)),
            egui::CornerRadius::same(2),
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 190),
        );
        let app_text = if row.app.is_empty() {
            "未归因（系统 IO）".to_string()
        } else {
            theme::nice_name(&row.app)
        };
        let icon_rect = Rect::from_min_size(
            Pos2::new(rect.left() + pad + 8.0, top + 3.0),
            Vec2::new(13.0, 13.0),
        );
        let entry = AppEntry {
            name: row.app.clone(),
            pid: row.pid,
            ..Default::default()
        };
        draw_app_icon(painter, icons, &entry, icon_rect);
        let cause = peak_cause(row);
        let mut message = format!(
            "{} · {} · {:.0}%",
            row.disk,
            app_text,
            row.load.unwrap_or(0.0)
        );
        if !cause.is_empty() {
            message.push_str(&format!(" · {cause}"));
        }
        text(
            painter,
            Pos2::new(rect.left() + pad + 27.0, top + 10.0),
            Align2::LEFT_CENTER,
            &elide(painter, &message, 8.0, inner - 120.0),
            8.0,
            TEXT_SOFT,
        );
        text(
            painter,
            Pos2::new(rect.right() - pad, top + 10.0),
            Align2::RIGHT_CENTER,
            &ago(row.ts),
            7.4,
            Color32::from_rgb(111, 122, 141),
        );
    }
}

fn peak_cause(row: &HistoryPoint) -> String {
    if row.read <= 0.0 && row.write <= 0.0 {
        return String::new();
    }
    let mut flow = if row.write >= row.read * 1.5 && row.write > 0.0 {
        format!("写入 {}", theme::fmt_rate(row.write))
    } else if row.read >= row.write * 1.5 && row.read > 0.0 {
        format!("读取 {}", theme::fmt_rate(row.read))
    } else {
        format!("读写 {}", theme::fmt_rate(row.read + row.write))
    };
    if row.queue >= 0.5 {
        if row.queue < 10.0 {
            flow.push_str(&format!(" · 队列 {:.1}", row.queue));
        } else {
            flow.push_str(&format!(" · 队列 {:.0}", row.queue));
        }
    }
    flow
}

fn ago(stamp: i64) -> String {
    let seconds = (now_secs() as i64 - stamp).max(0) as f32;
    if seconds < 3600.0 {
        format!("{:.0} 分钟前", seconds / 60.0)
    } else if seconds < 86400.0 {
        format!("{:.1} 小时前", seconds / 3600.0)
    } else {
        format!("{:.1} 天前", seconds / 86400.0)
    }
}

fn section_label(painter: &Painter, pos: Pos2, value: &str) {
    text(painter, pos, Align2::LEFT_CENTER, value, 8.2, Color32::from_rgb(111, 122, 141));
}

fn separator(painter: &Painter, left: f32, right: f32, y: f32) {
    painter.line_segment(
        [Pos2::new(left, y), Pos2::new(right, y)],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 16)),
    );
}

fn toggle_row(
    ui: &mut egui::Ui,
    painter: &Painter,
    rect: Rect,
    label: &str,
    value: bool,
    enabled: bool,
) -> bool {
    let response = ui.interact(rect, ui.id().with(("toggle", label)), Sense::click());
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    text(
        painter,
        Pos2::new(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        label,
        9.2,
        if enabled { TEXT_SOFT } else { DIM },
    );
    let track = Rect::from_min_size(
        Pos2::new(rect.right() - 36.0, rect.center().y - 10.0),
        Vec2::new(36.0, 20.0),
    );
    let knob = ui
        .ctx()
        .animate_bool_with_time(ui.id().with(("knob", label)), value, 0.14);
    let fill = if value {
        Color32::from_rgb(34, 197, 94)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 26)
    };
    painter.rect_filled(track, egui::CornerRadius::same(10), fill);
    painter.rect_stroke(
        track,
        egui::CornerRadius::same(10),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 24)),
        egui::StrokeKind::Inside,
    );
    let x = 3.0 + knob * 16.0;
    painter.circle_filled(
        Pos2::new(track.left() + x + 7.0, track.center().y + 0.6),
        7.0,
        Color32::from_rgba_unmultiplied(0, 0, 0, 60),
    );
    painter.circle_filled(
        Pos2::new(track.left() + x + 7.0, track.center().y),
        7.0,
        if value {
            Color32::from_rgb(246, 255, 251)
        } else {
            Color32::from_rgb(198, 208, 222)
        },
    );
    enabled && response.clicked()
}

fn button(
    ui: &mut egui::Ui,
    painter: &Painter,
    rect: Rect,
    label: &str,
    enabled: bool,
    danger: bool,
) -> bool {
    let response = if enabled {
        ui.interact(rect, ui.id().with(("button", label)), Sense::click())
    } else {
        ui.interact(rect, ui.id().with(("button", label)), Sense::hover())
    };
    let hovered = enabled && response.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let fill = if danger {
        if hovered {
            Color32::from_rgba_unmultiplied(239, 68, 68, 52)
        } else {
            Color32::from_rgba_unmultiplied(239, 68, 68, 26)
        }
    } else if hovered {
        Color32::from_rgba_unmultiplied(255, 255, 255, 22)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 10)
    };
    painter.rect_filled(rect, egui::CornerRadius::same(7), fill);
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(7),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, if enabled { 18 } else { 8 })),
        egui::StrokeKind::Inside,
    );
    text(
        painter,
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        8.6,
        if !enabled {
            Color32::from_rgb(83, 94, 113)
        } else if danger {
            theme::RED_TONE
        } else {
            TEXT_SOFT
        },
    );
    enabled && response.clicked()
}

fn segmented(ui: &mut egui::Ui, painter: &Painter, rect: Rect, current: u64) -> Option<u64> {
    let gap = 2.0;
    let width = (rect.width() - gap * 4.0) / 4.0;
    let mut picked = None;
    painter.rect_filled(rect, egui::CornerRadius::same(7), Color32::from_rgba_unmultiplied(255, 255, 255, 12));
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(7),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 14)),
        egui::StrokeKind::Inside,
    );
    for (index, value) in INTERVALS.iter().enumerate() {
        let cell = Rect::from_min_size(
            Pos2::new(rect.left() + gap + index as f32 * (width + gap), rect.top() + gap),
            Vec2::new(width, rect.height() - gap * 2.0),
        );
        let response = ui.interact(cell, ui.id().with(("seg", value)), Sense::click());
        let selected = *value == current;
        if selected {
            painter.rect_filled(cell, egui::CornerRadius::same(5), Color32::from_rgba_unmultiplied(255, 255, 255, 28));
        } else if response.hovered() {
            painter.rect_filled(cell, egui::CornerRadius::same(5), Color32::from_rgba_unmultiplied(255, 255, 255, 12));
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let label = if *value == 1000 {
            "1s".to_string()
        } else if *value == 1500 {
            "1.5s".to_string()
        } else {
            format!("{}s", value / 1000)
        };
        text(
            painter,
            cell.center(),
            Align2::CENTER_CENTER,
            &label,
            8.0,
            if selected { TEXT } else { Color32::from_rgb(141, 153, 173) },
        );
        if response.clicked() {
            picked = Some(*value);
        }
    }
    picked
}
