use crate::icons::Icons;
use crate::model::{AppEntry, DiskStat, Metrics};
use crate::theme::{self, DIM, DIM_SOFT, TEXT, TEXT_SOFT};
use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, Vec2};
use std::collections::{HashMap, VecDeque};

pub const HUD_W: f32 = 221.0;
pub const BASE_H: f32 = 412.0;
const CARD_X: f32 = 8.0;
const LEFT: f32 = 20.0;
const RIGHT: f32 = 203.0;
const SECTION_TOPS: [f32; 3] = [28.0, 154.0, 280.0];
const ROW_START: f32 = 55.0;
const ROW_HEIGHT: f32 = 18.0;
const DISK_TOP: f32 = 404.0;
const DISK_HEAD_H: f32 = 22.0;
const DISK_ROW_H: f32 = 21.0;
const DISK_MAX_ROWS: usize = 8;
const DISK_HIST_BUCKETS: usize = 40;
const DISK_BUCKET_SEC: i64 = 180;

pub fn height_for(rows: usize) -> f32 {
    if rows == 0 {
        BASE_H
    } else {
        (DISK_TOP + DISK_HEAD_H + rows.min(DISK_MAX_ROWS) as f32 * DISK_ROW_H + 20.0).ceil()
    }
}

pub struct DiskSpark {
    bucket: i64,
    series: HashMap<String, VecDeque<f32>>,
}

impl DiskSpark {
    pub fn new() -> Self {
        Self {
            bucket: 0,
            series: HashMap::new(),
        }
    }

    pub fn update(&mut self, disks: &[DiskStat], now: f64) {
        let bucket = (now as i64) / DISK_BUCKET_SEC;
        if self.bucket == 0 {
            self.bucket = bucket;
        }
        let roll = bucket != self.bucket;
        self.bucket = bucket;
        let alive: Vec<&str> = disks.iter().map(|disk| disk.name.as_str()).collect();
        self.series.retain(|name, _| alive.contains(&name.as_str()));
        for disk in disks {
            let queue = self.series.entry(disk.name.clone()).or_default();
            if roll {
                while queue.len() >= DISK_HIST_BUCKETS {
                    queue.pop_front();
                }
                queue.push_back(disk.load.clamp(0.0, 100.0));
            } else if let Some(last) = queue.back_mut() {
                *last = last.max(disk.load.clamp(0.0, 100.0));
            } else {
                queue.push_back(disk.load.clamp(0.0, 100.0));
            }
        }
    }

    fn values(&self, name: &str) -> Vec<Option<f32>> {
        let mut out = vec![None; DISK_HIST_BUCKETS];
        let Some(queue) = self.series.get(name) else {
            return out;
        };
        let start = DISK_HIST_BUCKETS.saturating_sub(queue.len());
        for (index, value) in queue.iter().enumerate() {
            out[start + index] = Some(*value);
        }
        out
    }
}

impl Default for DiskSpark {
    fn default() -> Self {
        Self::new()
    }
}

impl DiskSpark {
    pub fn seed_demo(&mut self, disks: &[DiskStat]) {
        self.bucket = (crate::history::now_secs() as i64) / DISK_BUCKET_SEC;
        for (disk_index, disk) in disks.iter().enumerate() {
            let mut queue = VecDeque::with_capacity(DISK_HIST_BUCKETS);
            for index in 0..DISK_HIST_BUCKETS {
                let phase = index as f32 * 0.37 + disk_index as f32 * 1.1;
                let base = (disk.load * 0.55).min(70.0);
                let value =
                    (base + (phase.sin() * 0.5 + 0.5).powf(2.0) * 38.0).clamp(0.0, 99.0);
                queue.push_back(value);
            }
            self.series.insert(disk.name.clone(), queue);
        }
    }
}

#[derive(Default)]
pub struct HudResponse {
    pub open_settings: bool,
    pub start_drag: bool,
    pub menu_pos: Option<(f32, f32)>,
}

pub fn draw(
    ctx: &egui::Context,
    metrics: Option<&Metrics>,
    icons: &Icons,
    sparks: &DiskSpark,
    adjusting: bool,
    passthrough: bool,
) -> HudResponse {
    let mut response = HudResponse::default();
    let rows = metrics
        .map(|metrics| metrics.disks.len().min(DISK_MAX_ROWS))
        .unwrap_or(0);
    let height = height_for(rows);
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(HUD_W, height));

    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            let painter = ui.painter();
            draw_card(painter, screen, 16.0);

            let cpu_pct = metrics.map(|metrics| metrics.cpu);
            draw_section(painter, 0, "CPU", cpu_pct, "cpu");
            draw_bar(painter, 0, cpu_pct, "cpu");
            draw_cpu_caption(painter, metrics);
            draw_rows(
                painter,
                0,
                "cpu",
                metrics,
                icons,
                cpu_pct.map(|pct| theme::state_for("cpu", pct).tone()),
            );

            let gpu_pct = metrics.map(|metrics| metrics.gpu_pct());
            draw_section(painter, 1, "GPU", gpu_pct, "gpu");
            draw_bar(painter, 1, gpu_pct, "gpu");
            draw_gpu_caption(painter, metrics);
            draw_rows(
                painter,
                1,
                "gpu",
                metrics,
                icons,
                gpu_pct.map(|pct| theme::state_for("gpu", pct).tone()),
            );

            let mem_pct = metrics.map(|metrics| metrics.mem_pct());
            draw_section(painter, 2, "内存", mem_pct, "mem");
            draw_bar(painter, 2, mem_pct, "mem");
            draw_mem_caption(painter, metrics);
            draw_rows(
                painter,
                2,
                "mem",
                metrics,
                icons,
                mem_pct.map(|pct| theme::state_for("mem", pct).tone()),
            );

            if let Some(metrics) = metrics {
                draw_disks(painter, metrics, sparks);
            }

            if adjusting {
                painter.rect_stroke(
                    screen.shrink(9.5),
                    egui::CornerRadius::same(14),
                    Stroke::new(1.3, Color32::from_rgba_unmultiplied(131, 230, 197, 170)),
                    egui::StrokeKind::Inside,
                );
            }

            if !passthrough {
                let interact = ui.interact(screen, ui.id().with("hud-interact"), egui::Sense::click());
                let pressed = ctx.input(|input| input.pointer.primary_pressed());
                if pressed && interact.hovered() {
                    response.start_drag = true;
                }
                if interact.secondary_clicked() {
                    if let Some(pos) = ctx.input(|input| input.pointer.interact_pos()) {
                        response.menu_pos = Some((pos.x, pos.y));
                    }
                }
                if interact.double_clicked() {
                    response.open_settings = true;
                }
            }
        });
    response
}

pub fn draw_card(painter: &Painter, screen: Rect, radius: f32) {
    let card = Rect::from_min_max(
        Pos2::new(CARD_X, CARD_X),
        Pos2::new(screen.right() - CARD_X, screen.bottom() - CARD_X),
    );
    for index in (1..=8).rev() {
        let halo = card.expand(index as f32 * 0.9);
        let alpha = (4.0 + 10.0 * (1.0 - index as f32 / 8.0)).round() as u8;
        painter.rect_filled(
            halo,
            egui::CornerRadius::same((radius + index as f32 * 0.4) as u8),
            Color32::from_rgba_unmultiplied(0, 0, 0, alpha),
        );
    }
    gradient_rrect(
        painter,
        card,
        radius,
        theme::CARD_TOP,
        theme::CARD_BOTTOM,
        false,
    );
    let clipped = painter.with_clip_rect(card);
    radial_glow(
        &clipped,
        Pos2::new(card.right() - 48.0, card.top() + 12.0),
        185.0,
        Color32::from_rgba_unmultiplied(96, 128, 255, 17),
    );
    painter.rect_stroke(
        card,
        egui::CornerRadius::same(radius as u8),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 20)),
        egui::StrokeKind::Inside,
    );
}

pub fn radial_glow(painter: &Painter, center: Pos2, radius: f32, color: Color32) {
    let mut mesh = egui::epaint::Mesh::default();
    let edge = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 0);
    mesh.colored_vertex(center, color);
    let segments = 40;
    for index in 0..segments {
        let angle = std::f32::consts::TAU * index as f32 / segments as f32;
        mesh.colored_vertex(
            Pos2::new(
                center.x + radius * angle.cos(),
                center.y + radius * angle.sin(),
            ),
            edge,
        );
    }
    for index in 0..segments {
        mesh.add_triangle(
            0,
            1 + index as u32,
            1 + ((index + 1) % segments) as u32,
        );
    }
    painter.add(egui::Shape::mesh(mesh));
}

pub fn gradient_rrect(
    painter: &Painter,
    rect: Rect,
    radius: f32,
    start: Color32,
    end: Color32,
    horizontal: bool,
) {
    if rect.width() < 1.0 || rect.height() < 1.0 {
        return;
    }
    let radius = radius.min(rect.height() / 2.0).min(rect.width() / 2.0);
    // Feather the outline inwards by one pixel. Raw triangle fans have hard
    // edges and visible facets at 1x scale, which is what made the switch
    // tracks, progress bars and the window card look jagged.
    let feather = (radius * 0.08)
        .clamp(0.9, 2.0)
        .min(rect.height() * 0.34)
        .min(rect.width() * 0.34)
        .min(radius.max(0.6))
        .max(0.4);
    let steps = ((radius * 1.7).ceil() as usize).clamp(10, 64);

    let inner_rect = rect.shrink(feather);
    let inner_radius = (radius - feather)
        .min(inner_rect.height() / 2.0)
        .min(inner_rect.width() / 2.0);
    let inner = rounded_perimeter(inner_rect, inner_radius, steps);
    let outer = rounded_perimeter(rect, radius, steps);

    let t_at = |point: Pos2| -> f32 {
        if horizontal {
            ((point.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0)
        } else {
            let dx = rect.width().max(1.0);
            let dy = rect.height().max(1.0);
            (((point.x - rect.left()) * dx + (point.y - rect.top()) * dy)
                / (dx * dx + dy * dy))
                .clamp(0.0, 1.0)
        }
    };

    let mut mesh = egui::epaint::Mesh::default();
    mesh.colored_vertex(inner_rect.center(), lerp_color(start, end, 0.5));
    for point in &inner {
        mesh.colored_vertex(*point, lerp_color(start, end, t_at(*point)));
    }
    for point in &outer {
        let color = lerp_color(start, end, t_at(*point));
        mesh.colored_vertex(
            *point,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 0),
        );
    }
    let count = inner.len() as u32;
    for index in 0..count {
        let next = (index + 1) % count;
        let inner_a = 1 + index;
        let inner_b = 1 + next;
        let outer_a = 1 + count + index;
        let outer_b = 1 + count + next;
        mesh.add_triangle(0, inner_a, inner_b);
        mesh.add_triangle(inner_a, outer_a, outer_b);
        mesh.add_triangle(inner_a, outer_b, inner_b);
    }
    painter.add(egui::Shape::mesh(mesh));
}

fn rounded_perimeter(rect: Rect, radius: f32, steps: usize) -> Vec<Pos2> {
    let radius = radius.max(0.0);
    let corners = [
        (
            Pos2::new(rect.left() + radius, rect.top() + radius),
            180.0_f32,
            270.0_f32,
        ),
        (
            Pos2::new(rect.right() - radius, rect.top() + radius),
            270.0,
            360.0,
        ),
        (
            Pos2::new(rect.right() - radius, rect.bottom() - radius),
            0.0,
            90.0,
        ),
        (
            Pos2::new(rect.left() + radius, rect.bottom() - radius),
            90.0,
            180.0,
        ),
    ];
    let mut points = Vec::with_capacity(4 * (steps + 1));
    for (center, from, to) in corners {
        for step in 0..=steps {
            let angle = (from + (to - from) * step as f32 / steps as f32).to_radians();
            points.push(Pos2::new(
                center.x + radius * angle.cos(),
                center.y + radius * angle.sin(),
            ));
        }
    }
    points
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let a = a.to_array();
    let b = b.to_array();
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(mix(a[0], b[0]), mix(a[1], b[1]), mix(a[2], b[2]), mix(a[3], b[3]))
}

pub fn text(
    painter: &Painter,
    pos: Pos2,
    align: Align2,
    value: &str,
    size: f32,
    color: Color32,
) -> Rect {
    painter.text(pos, align, value, FontId::proportional(size), color)
}

pub fn elide(painter: &Painter, value: &str, size: f32, width: f32) -> String {
    let font = FontId::proportional(size);
    let galley = painter.layout_no_wrap(value.to_string(), font.clone(), TEXT);
    if galley.size().x <= width {
        return value.to_string();
    }
    let mut result = String::new();
    for ch in value.chars() {
        let candidate = format!("{result}{ch}");
        let wide = painter
            .layout_no_wrap(format!("{candidate}…"), font.clone(), TEXT)
            .size()
            .x;
        if wide > width {
            break;
        }
        result.push(ch);
    }
    result.push('…');
    result
}

fn draw_section(painter: &Painter, index: usize, label: &str, pct: Option<f32>, kind: &str) {
    let top = SECTION_TOPS[index];
    let accent = match kind {
        "cpu" => theme::CPU_TAG,
        "gpu" => theme::GPU_TAG,
        _ => theme::MEM_TAG,
    };
    painter.circle_filled(Pos2::new(LEFT - 4.0, top + 7.0), 3.4, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 55));
    painter.circle_filled(Pos2::new(LEFT - 4.0, top + 7.0), 2.0, accent);

    text(
        painter,
        Pos2::new(LEFT + 4.0, top + 7.0),
        Align2::LEFT_CENTER,
        label,
        9.0,
        Color32::from_rgb(141, 153, 173),
    );

    let (value, tone) = match pct {
        Some(pct) if pct.is_finite() => (
            theme::fmt_pct(pct),
            theme::state_for(kind, pct).tone(),
        ),
        _ => ("--".to_string(), Color32::from_rgb(140, 150, 168)),
    };
    let value_rect = text(
        painter,
        Pos2::new(RIGHT - 8.0, top + 7.0),
        Align2::RIGHT_CENTER,
        &value,
        17.5,
        tone,
    );
    text(
        painter,
        Pos2::new(value_rect.right() + 1.0, top + 8.0),
        Align2::LEFT_CENTER,
        "%",
        8.4,
        DIM,
    );
}

fn draw_bar(painter: &Painter, index: usize, pct: Option<f32>, kind: &str) {
    let bar = Rect::from_min_size(
        Pos2::new(LEFT, SECTION_TOPS[index] + 26.0),
        Vec2::new(RIGHT - LEFT, 5.0),
    );
    painter.rect_filled(
        bar,
        egui::CornerRadius::same(3),
        Color32::from_rgba_unmultiplied(255, 255, 255, 17),
    );
    let Some(pct) = pct else { return };
    let pct = theme::clamp_pct(pct);
    if pct <= 0.0 {
        return;
    }
    let (c1, c2, _) = theme::state_for(kind, pct).colors();
    let fill = Rect::from_min_size(
        bar.min,
        Vec2::new((bar.width() * pct / 100.0).max(2.0), bar.height()),
    );
    painter.rect_filled(
        fill.expand(3.2),
        egui::CornerRadius::same(6),
        Color32::from_rgba_unmultiplied(c2.r(), c2.g(), c2.b(), 26),
    );
    painter.rect_filled(
        fill.expand(1.4),
        egui::CornerRadius::same(4),
        Color32::from_rgba_unmultiplied(c2.r(), c2.g(), c2.b(), 42),
    );
    gradient_rrect(painter, fill, 2.5, c1, c2, true);
}

fn draw_cpu_caption(painter: &Painter, metrics: Option<&Metrics>) {
    let top = SECTION_TOPS[0] + 38.0;
    let Some(metrics) = metrics else {
        text(painter, Pos2::new(LEFT, top + 7.0), Align2::LEFT_CENTER, "处理器", 8.0, DIM_SOFT);
        return;
    };
    let per_core = &metrics.per_core;
    let strip_w = core_strip_width(per_core.len());
    let left_w = (RIGHT - LEFT - strip_w - 10.0).max(30.0);
    let model = elide(painter, &metrics.cpu_model, 8.0, left_w);
    text(
        painter,
        Pos2::new(LEFT, top + 7.0),
        Align2::LEFT_CENTER,
        &model,
        8.0,
        DIM_SOFT,
    );
    if per_core.is_empty() {
        text(
            painter,
            Pos2::new(RIGHT, top + 7.0),
            Align2::RIGHT_CENTER,
            &format!("{} 线程", metrics.cores),
            8.0,
            DIM_SOFT,
        );
    } else {
        draw_core_bars(painter, per_core, top + 1.0);
    }
}

fn core_metrics(count: usize) -> (f32, f32) {
    if count == 0 {
        return (0.0, 0.0);
    }
    let pitch = (110.0 / count as f32).min(4.9);
    (pitch, (pitch - 1.0).max(1.6))
}

fn core_strip_width(count: usize) -> f32 {
    if count == 0 {
        return 0.0;
    }
    let (pitch, _) = core_metrics(count);
    count as f32 * pitch - 1.0
}

fn draw_core_bars(painter: &Painter, per_core: &[f32], top: f32) {
    let (pitch, width) = core_metrics(per_core.len());
    let left = RIGHT - core_strip_width(per_core.len());
    for (index, value) in per_core.iter().enumerate() {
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
                Pos2::new(left + index as f32 * pitch, top),
                Vec2::new(width, 12.0),
            ),
            egui::CornerRadius::same(1),
            color,
        );
    }
}

fn draw_gpu_caption(painter: &Painter, metrics: Option<&Metrics>) {
    let top = SECTION_TOPS[1] + 38.0;
    let gpu = metrics.and_then(|metrics| metrics.gpu.as_ref());
    let name = gpu
        .map(|gpu| theme::shorten_gpu_name(&gpu.name))
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| "GPU".to_string());
    let right = match gpu {
        Some(gpu) if gpu.total_mb > 0 => {
            let free = gpu.total_mb.saturating_sub(gpu.used_mb);
            format!(
                "可用 {:.1}G/{:.1}G",
                free as f64 / 1024.0,
                gpu.total_mb as f64 / 1024.0
            )
        }
        _ => "显存 --".to_string(),
    };
    text(
        painter,
        Pos2::new(LEFT, top + 7.0),
        Align2::LEFT_CENTER,
        &elide(painter, &name, 8.0, 96.0),
        8.0,
        DIM_SOFT,
    );
    text(
        painter,
        Pos2::new(RIGHT, top + 7.0),
        Align2::RIGHT_CENTER,
        &right,
        8.0,
        Color32::from_rgb(93, 104, 123),
    );
}

fn draw_mem_caption(painter: &Painter, metrics: Option<&Metrics>) {
    let top = SECTION_TOPS[2] + 38.0;
    let Some(metrics) = metrics else {
        text(painter, Pos2::new(LEFT, top + 7.0), Align2::LEFT_CENTER, "可用 --", 8.0, DIM_SOFT);
        return;
    };
    let free = metrics.mem_total.saturating_sub(metrics.mem_used);
    let hw = mem_hw_text(metrics);
    if !hw.is_empty() {
        text(
            painter,
            Pos2::new(LEFT, top + 7.0),
            Align2::LEFT_CENTER,
            &elide(painter, &hw, 8.0, 90.0),
            8.0,
            Color32::from_rgb(93, 104, 123),
        );
    }
    let avail = if metrics.mem_total > 0 {
        format!(
            "可用 {:.0}G/{:.2}G",
            free as f64 / 1024.0 / 1024.0 / 1024.0,
            metrics.mem_total as f64 / 1024.0 / 1024.0 / 1024.0
        )
    } else {
        "可用 --".to_string()
    };
    text(
        painter,
        Pos2::new(RIGHT, top + 7.0),
        Align2::RIGHT_CENTER,
        &avail,
        8.0,
        DIM_SOFT,
    );
}

fn mem_hw_text(metrics: &Metrics) -> String {
    let Some(hw) = &metrics.mem_hw else {
        return String::new();
    };
    let kind = theme::mem_type_name(hw.mem_type);
    match (hw.speed, hw.count) {
        (speed, count) if speed > 0 && count > 0 => {
            if kind == "内存" {
                format!("{speed}MHz ×{count}")
            } else {
                format!("{kind} {speed} ×{count}")
            }
        }
        (speed, _) if speed > 0 => format!("{speed}MHz"),
        (_, count) if count > 0 => format!("{count} 根"),
        _ => String::new(),
    }
}

fn draw_rows(
    painter: &Painter,
    index: usize,
    kind: &str,
    metrics: Option<&Metrics>,
    icons: &Icons,
    tone: Option<Color32>,
) {
    let top = SECTION_TOPS[index] + ROW_START;
    let items: Vec<&AppEntry> = metrics
        .map(|metrics| metrics.top(kind, 3))
        .unwrap_or_default();
    if items.is_empty() {
        let placeholder = if kind == "gpu" { "暂无 GPU 占用" } else { "空闲" };
        text(
            painter,
            Pos2::new(LEFT + 16.0, top + 9.0),
            Align2::LEFT_CENTER,
            placeholder,
            8.4,
            Color32::from_rgba_unmultiplied(255, 255, 255, 70),
        );
        return;
    }
    let tone = tone.unwrap_or(theme::GREEN_TONE);
    for (rank, app) in items.iter().enumerate() {
        let y = top + rank as f32 * ROW_HEIGHT;
        text(
            painter,
            Pos2::new(LEFT, y + ROW_HEIGHT / 2.0),
            Align2::LEFT_CENTER,
            &(rank + 1).to_string(),
            7.4,
            if rank == 0 {
                tone
            } else {
                Color32::from_rgb(93, 104, 123)
            },
        );
        let icon_rect = Rect::from_min_size(
            Pos2::new(LEFT + 16.0, y + 2.0),
            Vec2::new(14.0, 14.0),
        );
        draw_app_icon(painter, icons, app, icon_rect);
        let value = row_value(kind, app);
        text(
            painter,
            Pos2::new(RIGHT, y + ROW_HEIGHT / 2.0),
            Align2::RIGHT_CENTER,
            &value,
            8.0,
            Color32::from_rgb(132, 144, 166),
        );
        let name = theme::nice_name(&app.name);
        text(
            painter,
            Pos2::new(LEFT + 35.0, y + ROW_HEIGHT / 2.0),
            Align2::LEFT_CENTER,
            &elide(painter, &name, 8.4, 89.0),
            8.4,
            TEXT_SOFT,
        );
    }
}

fn row_value(kind: &str, app: &AppEntry) -> String {
    if kind == "mem" {
        format!("{:.2} GB", app.mem as f64 / 1024.0 / 1024.0 / 1024.0)
    } else if kind == "gpu" {
        format!("{:.1}%", app.gpu)
    } else {
        format!("{:.1}%", app.cpu)
    }
}

pub fn draw_app_icon(painter: &Painter, icons: &Icons, app: &AppEntry, rect: Rect) {
    if let Some(texture) = icons.get(&app.name) {
        painter.image(
            texture.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
        return;
    }
    let seed: u32 = app.name.bytes().map(u32::from).sum();
    let hue = (seed.wrapping_mul(47) % 360) as f32;
    let color = hsv_color(hue, 0.42, 0.60, 0.82);
    painter.rect_filled(rect, egui::CornerRadius::same(4), color);
    let letter = app.name.chars().next().unwrap_or('?').to_uppercase().to_string();
    text(
        painter,
        rect.center(),
        Align2::CENTER_CENTER,
        &letter,
        7.0,
        Color32::from_rgb(245, 250, 255),
    );
}

fn hsv_color(hue: f32, saturation: f32, value: f32, alpha: f32) -> Color32 {
    let hue = hue.rem_euclid(360.0) / 60.0;
    let i = hue.floor() as i32;
    let f = hue - i as f32;
    let p = value * (1.0 - saturation);
    let q = value * (1.0 - saturation * f);
    let t = value * (1.0 - saturation * (1.0 - f));
    let (r, g, b) = match i {
        0 => (value, t, p),
        1 => (q, value, p),
        2 => (p, value, t),
        3 => (p, q, value),
        4 => (t, p, value),
        _ => (value, p, q),
    };
    Color32::from_rgba_unmultiplied(
        (r * 255.0) as u8,
        (g * 255.0) as u8,
        (b * 255.0) as u8,
        (alpha * 255.0) as u8,
    )
}

fn draw_disks(painter: &Painter, metrics: &Metrics, sparks: &DiskSpark) {
    let rows = metrics.disks.len().min(DISK_MAX_ROWS);
    if rows == 0 {
        return;
    }
    painter.circle_filled(
        Pos2::new(LEFT - 4.0, DISK_TOP + 7.0),
        3.4,
        Color32::from_rgba_unmultiplied(
            theme::DISK_TAG.r(),
            theme::DISK_TAG.g(),
            theme::DISK_TAG.b(),
            55,
        ),
    );
    painter.circle_filled(Pos2::new(LEFT - 4.0, DISK_TOP + 7.0), 2.0, theme::DISK_TAG);
    text(
        painter,
        Pos2::new(LEFT + 4.0, DISK_TOP + 7.0),
        Align2::LEFT_CENTER,
        "磁盘",
        9.0,
        Color32::from_rgb(141, 153, 173),
    );
    let peak = metrics
        .disks
        .iter()
        .map(|disk| theme::clamp_pct(disk.load))
        .fold(0.0f32, f32::max);
    text(
        painter,
        Pos2::new(RIGHT, DISK_TOP + 7.0),
        Align2::RIGHT_CENTER,
        &format!("负载 {peak:.0}%"),
        8.0,
        DIM,
    );

    for (index, disk) in metrics.disks.iter().take(rows).enumerate() {
        draw_disk_row(
            painter,
            disk,
            DISK_TOP + DISK_HEAD_H + index as f32 * DISK_ROW_H,
            sparks,
        );
    }
}

fn draw_disk_row(painter: &Painter, disk: &DiskStat, y: f32, sparks: &DiskSpark) {
    text(
        painter,
        Pos2::new(LEFT, y + DISK_ROW_H / 2.0),
        Align2::LEFT_CENTER,
        &disk.name,
        8.2,
        Color32::from_rgb(198, 208, 223),
    );
    let used = Metrics::disk_used_pct(disk);
    let bar = Rect::from_min_size(
        Pos2::new(LEFT + 21.0, y + 8.0),
        Vec2::new(34.0, 4.0),
    );
    painter.rect_filled(
        bar,
        egui::CornerRadius::same(2),
        Color32::from_rgba_unmultiplied(255, 255, 255, 20),
    );
    if used > 0.0 {
        let (c1, c2, _) = theme::state_for("disk", used).colors();
        let fill = Rect::from_min_size(
            bar.min,
            Vec2::new((bar.width() * used / 100.0).max(1.5), bar.height()),
        );
        gradient_rrect(painter, fill, 2.0, c1, c2, true);
    }
    text(
        painter,
        Pos2::new(LEFT + 58.0, y + DISK_ROW_H / 2.0),
        Align2::LEFT_CENTER,
        &format!("余 {}", theme::fmt_size_pair(disk.free, disk.total)),
        8.0,
        Color32::from_rgb(126, 138, 160),
    );
    draw_disk_spark(
        painter,
        &sparks.values(&disk.name),
        Rect::from_min_size(
            Pos2::new(RIGHT - 49.0, y + 4.5),
            Vec2::new(49.0, 11.0),
        ),
    );
}

fn draw_disk_spark(painter: &Painter, values: &[Option<f32>], rect: Rect) {
    let pitch = rect.width() / values.len() as f32;
    let width = (pitch - 0.45).max(0.6);
    for (index, value) in values.iter().enumerate() {
        let x = rect.left() + index as f32 * pitch;
        let Some(value) = value else {
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(x, rect.bottom() - 1.0),
                    Vec2::new(width, 1.0),
                ),
                egui::CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(255, 255, 255, 18),
            );
            continue;
        };
        let color = if *value >= 95.0 {
            theme::CORE_RED
        } else if *value >= 80.0 {
            theme::CORE_AMBER
        } else {
            theme::CORE_GREEN
        };
        let height = 2.5 + theme::clamp_pct(*value) / 100.0 * (rect.height() - 2.5);
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(x, rect.bottom() - height),
                Vec2::new(width, height),
            ),
            egui::CornerRadius::same(1),
            color,
        );
    }
}

pub fn default_hud_position() -> (i32, i32) {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    ((screen_w - HUD_W as i32 - 24), (60.0_f32.min(screen_h as f32 * 0.12)) as i32)
}

pub fn screen_size() -> (f32, f32) {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    unsafe {
        (
            GetSystemMetrics(SM_CXSCREEN) as f32,
            GetSystemMetrics(SM_CYSCREEN) as f32,
        )
    }
}
