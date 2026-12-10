use crate::config::{Config, INTERVALS};
use crate::history::{DiskHistory, HistoryPoint, BUCKET_SEC, RECENT_SEC};
use crate::hud::{self, draw_app_icon, elide, text};
use crate::icons::Icons;
use crate::model::{AppEntry, Metrics};
use crate::theme::{self, DIM, DIM_SOFT, TEXT};
use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Painter, PointerButton, Pos2, Rect, Sense, Stroke,
    Vec2,
};

pub const MAIN_W: f32 = 1000.0;
pub const MAIN_H: f32 = 700.0;
const PANE_X: f32 = 20.0;
const PANE_W: f32 = 268.0;
const BODY_TOP: f32 = 58.0;
const DASH_X: f32 = PANE_X + PANE_W + 16.0;
const DASH_W: f32 = MAIN_W - DASH_X - 20.0;
const CARD_GAP: f32 = 12.0;
const CARD_H: f32 = 300.0;
const DISK_TOP: f32 = 340.0;
const DISK_H: f32 = MAIN_H - BODY_TOP - 16.0 - DISK_TOP;
const DISK_ROWS_TOP: f32 = 31.0;
const DISK_ROW_PITCH: f32 = 18.0;
const DISK_CHART_TOP: f32 = 92.0;
const DISK_CHART_H: f32 = 82.0;
const GROUP_GAP: f32 = 9.0;
const CARD_INSET: f32 = 2.5;
const CARD_RADIUS: f32 = 26.0;
pub const WINDOW_RADIUS: f32 = 26.0;

const F_TITLE: f32 = 11.5;
const F_VALUE: f32 = 25.3;
const F_UNIT: f32 = 11.2;
const F_CAPTION: f32 = 10.1;
const F_RANK: f32 = 9.9;
const F_APP: f32 = 10.9;
const F_APP_VAL: f32 = 10.4;
const F_SECTION: f32 = 12.0;
const F_PILL: f32 = 9.9;
const F_LOGO: f32 = 10.9;
const F_SUB: f32 = 11.2;
const F_VERSION: f32 = 10.1;
const CHART_MAX_ZOOM: f32 = 512.0;
const RECENT_VIEW_SEC: f32 = 1800.0;

const PANE_TITLE: Color32 = Color32::from_rgb(238, 243, 251);
const PANE_LABEL: Color32 = Color32::from_rgb(219, 227, 240);
const PANE_GROUP: Color32 = Color32::from_rgb(111, 123, 144);
const PANE_LOGO: Color32 = Color32::from_rgb(131, 230, 197);
const PANE_VERSION: Color32 = Color32::from_rgb(98, 109, 129);
const PANE_VALUE: Color32 = Color32::from_rgb(143, 227, 196);
const SEG_TEXT: Color32 = Color32::from_rgb(141, 153, 173);
const SUBTITLE: Color32 = Color32::from_rgb(98, 109, 129);
const HEAD_HINT: Color32 = Color32::from_rgb(96, 107, 126);
const CARD_TITLE: Color32 = Color32::from_rgb(226, 233, 244);
const VALUE_DIM: Color32 = Color32::from_rgb(93, 104, 123);
const APP_TEXT: Color32 = Color32::from_rgb(196, 205, 220);
const APP_VALUE: Color32 = Color32::from_rgb(132, 144, 166);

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
}

#[derive(Default)]
pub struct PanelResult {
    pub changed: bool,
    pub actions: Vec<Action>,
}

#[derive(Clone, Copy, Debug)]
pub struct ChartView {
    zoom: f32,
    offset: f32,
    initialized: bool,
}

impl Default for ChartView {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            offset: 0.0,
            initialized: false,
        }
    }
}

pub fn draw(
    ctx: &egui::Context,
    cfg: &mut Config,
    metrics: Option<&Metrics>,
    history: &DiskHistory,
    icons: &mut Icons,
    chart: &mut ChartView,
    toast: Option<&str>,
) -> PanelResult {
    let mut result = PanelResult::default();
    let mut tooltip: Option<(Pos2, String)> = None;
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            let painter = ui.painter().clone();
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(MAIN_W, MAIN_H));
            draw_background(&painter, screen);
            draw_header(ui, &painter, &mut result);
            draw_pane(ui, &painter, cfg, toast, &mut result, &mut tooltip);
            draw_dashboard(ui, ctx, &painter, metrics, history, icons, chart);
            if let Some((pos, text)) = &tooltip {
                draw_tooltip(&painter, *pos, text);
            }
        });
    result
}

fn draw_tooltip(painter: &Painter, anchor: Pos2, message: &str) {
    let galley = painter.layout(
        message.to_owned(),
        FontId::proportional(11.0),
        PANE_LABEL,
        268.0,
    );
    let padding = Vec2::new(10.0, 8.0);
    let size = galley.size() + padding * 2.0;
    let mut origin = Pos2::new(anchor.x + 16.0, anchor.y + 18.0);
    if origin.x + size.x > MAIN_W - 10.0 {
        origin.x = MAIN_W - 10.0 - size.x;
    }
    if origin.y + size.y > MAIN_H - 10.0 {
        origin.y = anchor.y - size.y - 10.0;
    }
    let rect = Rect::from_min_size(origin, size);
    painter.rect_filled(rect, egui::CornerRadius::same(8), rgba(19, 24, 33, 250));
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(8),
        Stroke::new(1.0, rgba(176, 194, 226, 46)),
        egui::StrokeKind::Inside,
    );
    painter.galley(rect.min + padding, galley, PANE_LABEL);
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    // egui premultiplies `from_rgba_unmultiplied` in linear space, which makes
    // low-alpha whites far brighter than Qt's sRGB composition. Qt composites
    // in sRGB byte space, so premultiply directly to match the Python look.
    let mul = |value: u8| -> u8 {
        ((value as u16 * a as u16 + 127) / 255) as u8
    };
    Color32::from_rgba_premultiplied(mul(r), mul(g), mul(b), a)
}

fn fade(color: Color32, factor: f32) -> Color32 {
    let factor = factor.clamp(0.0, 1.0);
    let scale = |value: u8| (value as f32 * factor).round() as u8;
    Color32::from_rgba_premultiplied(
        scale(color.r()),
        scale(color.g()),
        scale(color.b()),
        scale(color.a()),
    )
}

fn lighten(color: Color32, factor: f32) -> Color32 {
    let t = (factor - 1.0).clamp(0.0, 1.0);
    let mix = |value: u8| -> u8 {
        (value as f32 + (255.0 - value as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgb(mix(color.r()), mix(color.g()), mix(color.b()))
}

fn bold_text(
    painter: &Painter,
    pos: Pos2,
    align: Align2,
    value: &str,
    size: f32,
    color: Color32,
) {
    painter.text(pos, align, value, theme::bold_font(size), color);
}

fn spaced_text(
    painter: &Painter,
    pos: Pos2,
    value: &str,
    size: f32,
    color: Color32,
    spacing: f32,
) {
    let font = theme::bold_font(size);
    let mut x = pos.x;
    for ch in value.chars() {
        let glyph = ch.to_string();
        let width = painter
            .layout_no_wrap(glyph.clone(), font.clone(), color)
            .size()
            .x;
        painter.text(
            Pos2::new(x, pos.y),
            Align2::LEFT_CENTER,
            glyph,
            font.clone(),
            color,
        );
        x += width + spacing;
    }
}

fn dashed_h(painter: &Painter, left: f32, right: f32, y: f32, color: Color32) {
    let mut x = left;
    while x < right {
        let end = (x + 4.0).min(right);
        painter.line_segment(
            [Pos2::new(x, y), Pos2::new(end, y)],
            Stroke::new(1.0, color),
        );
        x += 7.0;
    }
}

fn draw_background(painter: &Painter, screen: Rect) {
    let card = screen.shrink(CARD_INSET);
    hud::gradient_rrect(
        painter,
        card,
        CARD_RADIUS,
        rgba(24, 29, 39, 246),
        rgba(12, 15, 21, 250),
        false,
    );
    let clipped = painter.with_clip_rect(card);
    hud::radial_glow(
        &clipped,
        Pos2::new(card.right() - 40.0, card.top() + 16.0),
        240.0,
        rgba(96, 128, 255, 34),
    );
    painter.rect_stroke(
        card,
        egui::CornerRadius::same(CARD_RADIUS as u8),
        Stroke::new(1.0, rgba(176, 194, 226, 68)),
        egui::StrokeKind::Inside,
    );
    let inner = card.shrink(3.0);
    painter.rect_stroke(
        inner,
        egui::CornerRadius::same((CARD_RADIUS - 3.0) as u8),
        Stroke::new(1.0, rgba(255, 255, 255, 12)),
        egui::StrokeKind::Inside,
    );
}

fn draw_header(ui: &mut egui::Ui, painter: &Painter, result: &mut PanelResult) {
    spaced_text(
        painter,
        Pos2::new(24.0, 24.0),
        "SYS HUD",
        F_LOGO,
        PANE_LOGO,
        1.6,
    );
    text(
        painter,
        Pos2::new(104.0, 24.0),
        Align2::LEFT_CENTER,
        "监控中心",
        F_SUB,
        SUBTITLE,
    );
    text(
        painter,
        Pos2::new(940.0, 24.0),
        Align2::RIGHT_CENTER,
        &format!("v{}", env!("CARGO_PKG_VERSION")),
        F_VERSION,
        rgba(83, 94, 113, 255),
    );
    painter.line_segment(
        [Pos2::new(20.0, 46.0), Pos2::new(MAIN_W - 20.0, 46.0)],
        Stroke::new(1.0, rgba(255, 255, 255, 14)),
    );

    let drag_rect = Rect::from_min_size(Pos2::new(8.0, 8.0), Vec2::new(MAIN_W - 74.0, 38.0));
    let drag = ui.interact(drag_rect, ui.id().with("panel-drag"), Sense::click_and_drag());
    if drag.drag_started() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }

    let close = Rect::from_min_size(Pos2::new(MAIN_W - 46.0, 12.0), Vec2::new(28.0, 28.0));
    let response = ui.interact(close, ui.id().with("close"), Sense::click());
    if response.hovered() {
        painter.rect_filled(
            close,
            egui::CornerRadius::same(7),
            rgba(255, 255, 255, 20),
        );
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let color = if response.hovered() {
        Color32::WHITE
    } else {
        Color32::from_rgb(141, 153, 173)
    };
    painter.line_segment(
        [
            Pos2::new(close.left() + 9.0, close.top() + 9.0),
            Pos2::new(close.right() - 9.0, close.bottom() - 9.0),
        ],
        Stroke::new(1.2, color),
    );
    painter.line_segment(
        [
            Pos2::new(close.right() - 9.0, close.top() + 9.0),
            Pos2::new(close.left() + 9.0, close.bottom() - 9.0),
        ],
        Stroke::new(1.2, color),
    );
    if response.clicked() {
        result.actions.push(Action::Close);
    }
}

fn pane_group(painter: &Painter, rect: Rect) {
    painter.rect_filled(rect, egui::CornerRadius::same(10), rgba(255, 255, 255, 6));
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(10),
        Stroke::new(1.0, rgba(255, 255, 255, 16)),
        egui::StrokeKind::Inside,
    );
}

fn pane_group_title(painter: &Painter, x: f32, y: f32, value: &str) {
    spaced_text(painter, Pos2::new(x, y), value, 10.0, PANE_GROUP, 1.6);
}

fn pane_label(painter: &Painter, x: f32, y: f32, value: &str) {
    text(
        painter,
        Pos2::new(x, y),
        Align2::LEFT_CENTER,
        value,
        12.0,
        PANE_LABEL,
    );
}

#[derive(Clone, Copy, PartialEq)]
enum ButtonKind {
    Normal,
    Danger,
}

fn pane_button(
    ui: &mut egui::Ui,
    painter: &Painter,
    rect: Rect,
    label: &str,
    kind: ButtonKind,
) -> bool {
    let id = ui.id().with(("pane-btn", label));
    let response = ui.interact(rect, id, Sense::click());
    let hovered = response.hovered();
    let (border, fill, text_color, hover_fill) = match kind {
        ButtonKind::Normal => (
            rgba(255, 255, 255, 26),
            rgba(255, 255, 255, 14),
            PANE_LABEL,
            rgba(255, 255, 255, 28),
        ),
        ButtonKind::Danger => (
            rgba(239, 68, 68, 70),
            rgba(239, 68, 68, 20),
            Color32::from_rgb(255, 154, 167),
            rgba(239, 68, 68, 40),
        ),
    };
    painter.rect_filled(
        rect,
        egui::CornerRadius::same(7),
        if hovered { hover_fill } else { fill },
    );
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(7),
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    text(
        painter,
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        11.0,
        text_color,
    );
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.clicked()
}

fn pane_switch(
    ui: &mut egui::Ui,
    painter: &Painter,
    rect: Rect,
    on: bool,
    tip: &str,
    tooltip: &mut Option<(Pos2, String)>,
) -> bool {
    let id = ui.id().with(("pane-switch", rect.left() as i32, rect.top() as i32));
    let response = ui.interact(rect, id, Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        if let Some(pos) = response.hover_pos() {
            *tooltip = Some((pos, tip.to_owned()));
        }
    }
    let track = Rect::from_min_size(
        Pos2::new(rect.left() + 0.5, rect.top() + 0.5),
        Vec2::new(rect.width() - 1.0, rect.height() - 1.0),
    );
    if on {
        hud::gradient_rrect(
            painter,
            track,
            10.0,
            rgba(34, 197, 94, 230),
            rgba(52, 211, 153, 230),
            true,
        );
    } else {
        painter.rect_filled(track, egui::CornerRadius::same(10), rgba(255, 255, 255, 26));
    }
    painter.rect_stroke(
        track,
        egui::CornerRadius::same(10),
        Stroke::new(1.0, rgba(255, 255, 255, if on { 84 } else { 24 })),
        egui::StrokeKind::Inside,
    );
    let knob_x = rect.left() + if on { 26.0 } else { 10.0 };
    painter.circle_filled(
        Pos2::new(knob_x + 0.6, rect.top() + 11.6),
        7.0,
        rgba(0, 0, 0, 60),
    );
    painter.circle_filled(
        Pos2::new(knob_x, rect.top() + 10.0),
        7.0,
        if on {
            Color32::from_rgb(246, 255, 251)
        } else {
            Color32::from_rgb(198, 208, 222)
        },
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.clicked()
}

fn pane_slider(
    ui: &mut egui::Ui,
    painter: &Painter,
    rect: Rect,
    value: f32,
    min: f32,
    max: f32,
    key: &str,
) -> Option<f32> {
    let id = ui.id().with(("pane-slider", key));
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let mut next = value;
    if let Some(pos) = response.interact_pointer_pos() {
        if response.dragged() || response.clicked() {
            let usable = (rect.width() - 12.0).max(1.0);
            let t = ((pos.x - rect.left() - 6.0) / usable).clamp(0.0, 1.0);
            next = min + t * (max - min);
        }
    }
    let center_y = rect.center().y;
    let groove = Rect::from_min_size(
        Pos2::new(rect.left(), center_y - 2.0),
        Vec2::new(rect.width(), 4.0),
    );
    painter.rect_filled(groove, egui::CornerRadius::same(2), rgba(255, 255, 255, 24));
    let t = ((next - min) / (max - min)).clamp(0.0, 1.0);
    let handle_x = rect.left() + 6.0 + t * (rect.width() - 12.0);
    if t > 0.0 {
        let fill = Rect::from_min_size(
            groove.min,
            Vec2::new((handle_x - rect.left()).max(2.0), groove.height()),
        );
        painter.rect_filled(
            fill,
            egui::CornerRadius::same(2),
            Color32::from_rgb(52, 211, 153),
        );
    }
    painter.circle_filled(
        Pos2::new(handle_x, center_y),
        6.0,
        Color32::from_rgb(234, 255, 246),
    );
    painter.circle_stroke(
        Pos2::new(handle_x, center_y),
        6.0,
        Stroke::new(2.0, Color32::from_rgb(52, 211, 153)),
    );
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if (next - value).abs() > f32::EPSILON {
        Some(next)
    } else {
        None
    }
}

fn pane_segmented(
    ui: &mut egui::Ui,
    painter: &Painter,
    rect: Rect,
    current: u64,
) -> Option<u64> {
    painter.rect_filled(rect, egui::CornerRadius::same(7), rgba(255, 255, 255, 12));
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(7),
        Stroke::new(1.0, rgba(255, 255, 255, 14)),
        egui::StrokeKind::Inside,
    );
    let labels = ["1s", "1.5s", "2s", "3s"];
    let width = (rect.width() - 4.0 - 6.0) / 4.0;
    let mut picked = None;
    for (index, value) in INTERVALS.iter().enumerate() {
        let button = Rect::from_min_size(
            Pos2::new(
                rect.left() + 2.0 + index as f32 * (width + 2.0),
                rect.top() + 2.0,
            ),
            Vec2::new(width, rect.height() - 4.0),
        );
        let id = ui.id().with(("seg", index));
        let response = ui.interact(button, id, Sense::click());
        let selected = *value == current;
        if selected {
            painter.rect_filled(
                button,
                egui::CornerRadius::same(5),
                rgba(255, 255, 255, 34),
            );
        }
        let color = if selected {
            Color32::WHITE
        } else if response.hovered() {
            Color32::from_rgb(232, 238, 248)
        } else {
            SEG_TEXT
        };
        text(
            painter,
            button.center(),
            Align2::CENTER_CENTER,
            labels[index],
            11.0,
            color,
        );
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if response.clicked() {
            picked = Some(*value);
        }
    }
    picked
}

fn draw_pane(
    ui: &mut egui::Ui,
    painter: &Painter,
    cfg: &mut Config,
    toast: Option<&str>,
    result: &mut PanelResult,
    tooltip: &mut Option<(Pos2, String)>,
) {
    let x = PANE_X;
    let w = PANE_W;
    let top = BODY_TOP;

    bold_text(
        painter,
        Pos2::new(x + 2.0, top + 9.0),
        Align2::LEFT_CENTER,
        "设置",
        14.0,
        PANE_TITLE,
    );

    let g1 = top + 27.0;
    pane_group(
        painter,
        Rect::from_min_size(Pos2::new(x, g1), Vec2::new(w, 172.0)),
    );
    pane_group_title(painter, x + 13.0, g1 + 17.5, "显示");
    pane_label(painter, x + 13.0, g1 + 38.0, "刷新频率");
    if let Some(value) = pane_segmented(
        ui,
        painter,
        Rect::from_min_size(Pos2::new(x + 13.0, g1 + 50.0), Vec2::new(242.0, 24.0)),
        cfg.interval,
    ) {
        cfg.interval = value;
        result.changed = true;
    }
    pane_label(painter, x + 13.0, g1 + 90.0, "整体透明度");
    text(
        painter,
        Pos2::new(x + 255.0, g1 + 90.0),
        Align2::RIGHT_CENTER,
        &format!("{:.0}%", cfg.opacity * 100.0),
        11.0,
        PANE_VALUE,
    );
    if let Some(value) = pane_slider(
        ui,
        painter,
        Rect::from_min_size(Pos2::new(x + 13.0, g1 + 101.0), Vec2::new(242.0, 16.0)),
        cfg.opacity * 100.0,
        50.0,
        100.0,
        "opacity",
    ) {
        cfg.opacity = value / 100.0;
        result.changed = true;
    }
    pane_label(painter, x + 13.0, g1 + 133.0, "悬停透明度");
    text(
        painter,
        Pos2::new(x + 255.0, g1 + 133.0),
        Align2::RIGHT_CENTER,
        &format!("{:.0}%", cfg.hover_opacity * 100.0),
        11.0,
        PANE_VALUE,
    );
    if let Some(value) = pane_slider(
        ui,
        painter,
        Rect::from_min_size(Pos2::new(x + 13.0, g1 + 144.0), Vec2::new(242.0, 16.0)),
        cfg.hover_opacity * 100.0,
        4.0,
        60.0,
        "hover",
    ) {
        cfg.hover_opacity = value / 100.0;
        result.changed = true;
    }

    let g2 = g1 + 172.0 + GROUP_GAP;
    let g2_h = 146.0;
    pane_group(
        painter,
        Rect::from_min_size(Pos2::new(x, g2), Vec2::new(w, g2_h)),
    );
    pane_group_title(painter, x + 13.0, g2 + 17.5, "行为");
    pane_label(painter, x + 13.0, g2 + 39.0, "穿透模式");
    if pane_switch(
        ui,
        painter,
        Rect::from_min_size(Pos2::new(x + 219.0, g2 + 29.0), Vec2::new(36.0, 20.0)),
        cfg.passthrough,
        "开启后悬浮窗不拦截鼠标，鼠标移入时会临时透明；\n需要调整设置时从右下角托盘图标进入。",
        tooltip,
    ) {
        cfg.passthrough = !cfg.passthrough;
        result.changed = true;
    }
    let row = g2 + 78.0;
    pane_label(painter, x + 13.0, row, "始终置顶");
    if pane_switch(
        ui,
        painter,
        Rect::from_min_size(
            Pos2::new(x + 219.0, row - 10.0),
            Vec2::new(36.0, 20.0),
        ),
        cfg.always_on_top,
        "让悬浮窗始终显示在其它窗口的最上层。",
        tooltip,
    ) {
        cfg.always_on_top = !cfg.always_on_top;
        result.changed = true;
    }
    pane_label(painter, x + 13.0, row + 38.0, "开机自启");
    if pane_switch(
        ui,
        painter,
        Rect::from_min_size(
            Pos2::new(x + 219.0, row + 28.0),
            Vec2::new(36.0, 20.0),
        ),
        cfg.autostart,
        "开机时自动启动 SysHUD。",
        tooltip,
    ) {
        cfg.autostart = !cfg.autostart;
        result.changed = true;
    }

    let g3 = g2 + g2_h + GROUP_GAP;
    pane_group(
        painter,
        Rect::from_min_size(Pos2::new(x, g3), Vec2::new(w, 64.0)),
    );
    pane_group_title(painter, x + 13.0, g3 + 17.5, "窗口");
    pane_label(painter, x + 13.0, g3 + 39.0, "位置");
    if pane_button(
        ui,
        painter,
        Rect::from_min_size(Pos2::new(x + 183.0, g3 + 25.0), Vec2::new(72.0, 28.0)),
        "重置位置",
        ButtonKind::Normal,
    ) {
        result.actions.push(Action::ResetPosition);
    }

    let footer = top + 598.0;
    text(
        painter,
        Pos2::new(x, footer + 14.0),
        Align2::LEFT_CENTER,
        &format!("SysHUD {}", env!("CARGO_PKG_VERSION")),
        10.0,
        PANE_VERSION,
    );
    if pane_button(
        ui,
        painter,
        Rect::from_min_size(Pos2::new(x + 196.0, footer), Vec2::new(72.0, 28.0)),
        "退出应用",
        ButtonKind::Danger,
    ) {
        result.actions.push(Action::Quit);
    }

    if let Some(message) = toast {
        let pill = Rect::from_min_size(
            Pos2::new(x + 14.0, top + 520.0),
            Vec2::new(w - 28.0, 22.0),
        );
        painter.rect_filled(pill, egui::CornerRadius::same(7), rgba(20, 26, 36, 245));
        painter.rect_stroke(
            pill,
            egui::CornerRadius::same(7),
            Stroke::new(1.0, rgba(131, 230, 197, 90)),
            egui::StrokeKind::Inside,
        );
        text(
            painter,
            pill.center(),
            Align2::CENTER_CENTER,
            message,
            11.0,
            Color32::from_rgb(169, 240, 213),
        );
    }
}

fn draw_dashboard(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    painter: &Painter,
    metrics: Option<&Metrics>,
    history: &DiskHistory,
    icons: &mut Icons,
    chart: &mut ChartView,
) {
    text(
        painter,
        Pos2::new(DASH_X, BODY_TOP + 11.0),
        Align2::LEFT_CENTER,
        "实时监控",
        F_SECTION,
        CARD_TITLE,
    );
    text(
        painter,
        Pos2::new(DASH_X + 74.0, BODY_TOP + 11.5),
        Align2::LEFT_CENTER,
        "Top 10 · 磁盘历史",
        F_CAPTION,
        HEAD_HINT,
    );
    let right = match metrics {
        Some(metrics) => format!("{} ms · {}", metrics.sample_ms, crate::winapi::local_hms()),
        None => "--".to_string(),
    };
    text(
        painter,
        Pos2::new(DASH_X + DASH_W, BODY_TOP + 11.0),
        Align2::RIGHT_CENTER,
        &right,
        F_CAPTION,
        DIM_SOFT,
    );

    let width = (DASH_W - CARD_GAP * 2.0) / 3.0;
    for (index, kind) in ["cpu", "gpu", "mem"].iter().enumerate() {
        let rect = Rect::from_min_size(
            Pos2::new(DASH_X + index as f32 * (width + CARD_GAP), BODY_TOP + 28.0),
            Vec2::new(width, CARD_H),
        );
        draw_metric_card(painter, rect, kind, metrics, icons);
    }
    draw_disk_card(
        ui,
        painter,
        Rect::from_min_size(
            Pos2::new(DASH_X, BODY_TOP + DISK_TOP),
            Vec2::new(DASH_W, DISK_H),
        ),
        metrics,
        history,
        icons,
        ctx,
        chart,
    );
}

fn card_base(painter: &Painter, rect: Rect) {
    painter.rect_filled(rect, egui::CornerRadius::same(12), rgba(255, 255, 255, 6));
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(12),
        Stroke::new(1.0, rgba(255, 255, 255, 16)),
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
    bold_text(
        painter,
        Pos2::new(rect.left() + pad, rect.top() + 19.0),
        Align2::LEFT_CENTER,
        title,
        F_TITLE,
        lighten(accent, 1.2),
    );

    let pct = metrics.map(|metrics| metrics.pct_for(kind));
    let tone = pct
        .map(|pct| theme::state_for(kind, pct).tone())
        .unwrap_or(DIM);
    let value = pct.map(theme::fmt_pct).unwrap_or_else(|| "--".to_string());
    let font = theme::bold_font(F_VALUE);
    let unit_w = painter
        .layout_no_wrap("%".to_string(), FontId::proportional(F_UNIT), DIM)
        .size()
        .x;
    painter.text(
        Pos2::new(rect.right() - pad - unit_w - 3.0, rect.top() + 16.0),
        Align2::RIGHT_CENTER,
        &value,
        font,
        tone,
    );
    if pct.is_some() {
        text(
            painter,
            Pos2::new(rect.right() - pad - unit_w, rect.top() + 16.0),
            Align2::LEFT_CENTER,
            "%",
            F_UNIT,
            DIM,
        );
    }

    let bar = Rect::from_min_size(
        Pos2::new(rect.left() + pad, rect.top() + 42.0),
        Vec2::new(rect.width() - pad * 2.0, 4.0),
    );
    painter.rect_filled(bar, egui::CornerRadius::same(2), rgba(255, 255, 255, 18));
    if let Some(pct) = pct.filter(|pct| *pct > 0.0) {
        let (c1, c2, _) = theme::state_for(kind, pct).colors();
        let fill = Rect::from_min_size(
            bar.min,
            Vec2::new(
                (bar.width() * theme::clamp_pct(pct) / 100.0).max(2.0),
                bar.height(),
            ),
        );
        hud::gradient_rrect(painter, fill, 2.0, c1, c2, true);
    }

    draw_metric_caption(painter, rect, kind, metrics);

    let row_top = rect.top() + 70.0;
    text(
        painter,
        Pos2::new(rect.right() - pad, row_top),
        Align2::RIGHT_CENTER,
        "TOP 10",
        F_CAPTION,
        rgba(83, 94, 113, 255),
    );
    let items: Vec<&AppEntry> = metrics
        .map(|metrics| metrics.top(kind, 10))
        .unwrap_or_default();
    if items.is_empty() {
        text(
            painter,
            Pos2::new(rect.left() + pad, row_top + 10.5),
            Align2::LEFT_CENTER,
            "暂无数据",
            F_APP,
            rgba(255, 255, 255, 60),
        );
        return;
    }
    for (rank, app) in items.iter().enumerate() {
        let y = row_top + rank as f32 * 21.0;
        bold_text(
            painter,
            Pos2::new(rect.left() + pad, y + 10.5),
            Align2::LEFT_CENTER,
            &(rank + 1).to_string(),
            F_RANK,
            if rank == 0 {
                lighten(accent, 1.15)
            } else {
                VALUE_DIM
            },
        );
        let icon_rect = Rect::from_min_size(
            Pos2::new(rect.left() + pad + 15.0, y + 3.5),
            Vec2::new(14.0, 14.0),
        );
        draw_app_icon(painter, icons, app, icon_rect);
        let value_text = match kind {
            "mem" => format!("{:.2} GB", app.mem as f64 / 1024.0 / 1024.0 / 1024.0),
            "gpu" => format!("{:.1}%", app.gpu),
            _ => format!("{:.1}%", app.cpu),
        };
        text(
            painter,
            Pos2::new(rect.right() - pad, y + 10.5),
            Align2::RIGHT_CENTER,
            &value_text,
            F_APP_VAL,
            APP_VALUE,
        );
        let name = theme::nice_name(&app.name);
        let name_w = rect.width() - pad * 2.0 - 15.0 - 16.0 - 58.0;
        text(
            painter,
            Pos2::new(rect.left() + pad + 33.0, y + 10.5),
            Align2::LEFT_CENTER,
            &elide(painter, &name, F_APP, name_w),
            F_APP,
            APP_TEXT,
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
            let pitch = (96.0 / count.max(1) as f32).min(4.2);
            let strip = if count > 0 {
                count as f32 * pitch - 1.2
            } else {
                0.0
            };
            let left_w = (inner - (strip + 7.0)).max(20.0);
            text(
                painter,
                Pos2::new(rect.left() + pad, top),
                Align2::LEFT_CENTER,
                &elide(
                    painter,
                    &short_cpu_model(&metrics.cpu_model),
                    F_CAPTION,
                    left_w,
                ),
                F_CAPTION,
                DIM_SOFT,
            );
            if strip > 0.0 {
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
                            Pos2::new(left + index as f32 * pitch, top - 5.5),
                            Vec2::new(bar_w, 11.0),
                        ),
                        egui::CornerRadius::same(1),
                        rgba(color.r(), color.g(), color.b(), 225),
                    );
                }
            } else if metrics.cores > 0 {
                text(
                    painter,
                    Pos2::new(rect.right() - pad, top),
                    Align2::RIGHT_CENTER,
                    &format!("{} 线程", metrics.cores),
                    F_CAPTION,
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
                            gpu.total_mb.saturating_sub(gpu.used_mb) as f64 / 1024.0,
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
            let hardware = metrics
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
            pair(painter, rect, pad, &hardware, &left);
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
            .layout_no_wrap(right.to_string(), FontId::proportional(F_CAPTION), TEXT)
            .size()
            .x
            .min(inner * 0.55)
    };
    let left_w = (inner - (right_w + 8.0)).max(20.0);
    text(
        painter,
        Pos2::new(rect.left() + pad, top),
        Align2::LEFT_CENTER,
        &elide(painter, left, F_CAPTION, left_w),
        F_CAPTION,
        DIM_SOFT,
    );
    if !right.is_empty() {
        text(
            painter,
            Pos2::new(rect.right() - pad, top),
            Align2::RIGHT_CENTER,
            &elide(painter, right, F_CAPTION, right_w),
            F_CAPTION,
            VALUE_DIM,
        );
    }
}

fn short_cpu_model(raw: &str) -> String {
    let cleaned = raw.replace("(R)", " ").replace("(TM)", " ");
    for token in cleaned.split_whitespace() {
        let lower = token.to_ascii_lowercase();
        for prefix in ["i3-", "i5-", "i7-", "i9-"] {
            if lower.starts_with(prefix) && token.len() >= 5 {
                return token
                    .trim_matches(|ch: char| !ch.is_ascii_alphanumeric())
                    .to_string();
            }
        }
    }
    if let Some(index) = cleaned.find("Ryzen") {
        let tail: Vec<&str> = cleaned[index..].split_whitespace().take(3).collect();
        if !tail.is_empty() {
            return tail.join(" ");
        }
    }
    if cleaned.trim().is_empty() {
        "处理器".to_string()
    } else {
        cleaned.trim().chars().take(28).collect()
    }
}

fn draw_disk_card(
    ui: &mut egui::Ui,
    painter: &Painter,
    rect: Rect,
    metrics: Option<&Metrics>,
    history: &DiskHistory,
    icons: &mut Icons,
    ctx: &egui::Context,
    view: &mut ChartView,
) {
    card_base(painter, rect);
    let pad = 16.0;
    text(
        painter,
        Pos2::new(rect.left() + pad, rect.top() + 18.0),
        Align2::LEFT_CENTER,
        "磁盘",
        F_SECTION,
        CARD_TITLE,
    );

    let (filled, first, last, peak) = history.stats();
    let span = match (first, last) {
        (Some(first), Some(last)) => ((last - first).max(0) as f32 / 3600.0 + 0.5).max(0.0),
        _ => 0.0,
    };
    let summary = if filled == 0 {
        "开始记录中".to_string()
    } else if span < 0.2 {
        format!("刚开始记录 · 峰值 {peak:.0}%")
    } else if span < 24.0 {
        format!("已记录 {span:.1} 小时 · 峰值 {peak:.0}%")
    } else {
        format!("近 7 天 · 峰值 {peak:.0}%")
    };
    text(
        painter,
        Pos2::new(rect.right() - pad, rect.top() + 18.0),
        Align2::RIGHT_CENTER,
        &summary,
        F_CAPTION,
        DIM_SOFT,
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
    let row_rect = |index: usize| {
        let col = index % 2;
        let row = index / 2;
        Rect::from_min_size(
            Pos2::new(
                rect.left() + pad + col as f32 * (col_w + gap),
                rect.top() + DISK_ROWS_TOP + row as f32 * DISK_ROW_PITCH,
            ),
            Vec2::new(col_w, DISK_ROW_PITCH),
        )
    };
    let row_hover = ui.ctx().pointer_hover_pos().and_then(|pointer| {
        names
            .iter()
            .enumerate()
            .find(|(index, _)| row_rect(*index).contains(pointer))
            .map(|(index, _)| index)
    });
    if names.is_empty() {
        text(
            painter,
            Pos2::new(rect.left() + pad, rect.top() + DISK_ROWS_TOP + 8.0),
            Align2::LEFT_CENTER,
            "等待首个采样…",
            F_CAPTION,
            rgba(255, 255, 255, 60),
        );
    }

    let chart = Rect::from_min_size(
        Pos2::new(rect.left() + pad, rect.top() + DISK_CHART_TOP),
        Vec2::new(inner, DISK_CHART_H),
    );
    let line_hover = draw_chart(ui, painter, chart, &names, history, view, row_hover);
    let focus = row_hover.or(line_hover);

    for (index, name) in names.iter().enumerate() {
        let col = index % 2;
        let row = index / 2;
        let x = rect.left() + pad + col as f32 * (col_w + gap);
        let y = rect.top() + DISK_ROWS_TOP + row as f32 * DISK_ROW_PITCH;
        let color = DISK_COLORS[index % DISK_COLORS.len()];
        let dim = |color: Color32| {
            if focus.is_some_and(|target| target != index) {
                fade(color, 0.3)
            } else {
                color
            }
        };
        bold_text(
            painter,
            Pos2::new(x, y + 8.0),
            Align2::LEFT_CENTER,
            name,
            F_PILL,
            dim(lighten(color, 1.25)),
        );
        if let Some(disk) = by_name(name) {
            let used = Metrics::disk_used_pct(disk);
            let state = theme::state_for("disk", used);
            let bar = Rect::from_min_size(
                Pos2::new(x + 19.0, y + 5.5),
                Vec2::new((col_w * 0.32).max(48.0), 5.0),
            );
            painter.rect_filled(
                bar,
                egui::CornerRadius::same(3),
                dim(rgba(255, 255, 255, 20)),
            );
            if used > 0.0 {
                let (c1, c2, _) = state.colors();
                let fill = Rect::from_min_size(
                    bar.min,
                    Vec2::new((bar.width() * used / 100.0).max(1.5), bar.height()),
                );
                hud::gradient_rrect(painter, fill, 2.5, dim(c1), dim(c2), true);
            }
            text(
                painter,
                Pos2::new(bar.right() + 6.0, y + 8.0),
                Align2::LEFT_CENTER,
                &format!("{used:.0}%"),
                F_CAPTION,
                dim(state.tone()),
            );
            text(
                painter,
                Pos2::new(bar.right() + 40.0, y + 8.0),
                Align2::LEFT_CENTER,
                &format!(
                    "余 {}G/{}G",
                    disk.free / 1024 / 1024 / 1024,
                    disk.total / 1024 / 1024 / 1024
                ),
                F_CAPTION,
                dim(DIM),
            );
            let load = theme::clamp_pct(disk.load);
            text(
                painter,
                Pos2::new(x + col_w, y + 8.0),
                Align2::RIGHT_CENTER,
                &format!("负载 {load:.0}%"),
                F_CAPTION,
                dim(if load >= 60.0 {
                    theme::state_for("disk", load).tone()
                } else {
                    Color32::from_rgb(113, 124, 143)
                }),
            );
        } else {
            text(
                painter,
                Pos2::new(x + 19.0, y + 8.0),
                Align2::LEFT_CENTER,
                "无容量数据",
                F_CAPTION,
                dim(DIM),
            );
        }
    }

    let peaks = history.peaks(3, 80.0);
    draw_peaks(painter, rect, pad, &peaks, icons, ctx);
}

fn draw_chart(
    ui: &mut egui::Ui,
    painter: &Painter,
    chart: Rect,
    names: &[String],
    history: &DiskHistory,
    view: &mut ChartView,
    row_focus: Option<usize>,
) -> Option<usize> {
    painter.line_segment(
        [
            Pos2::new(chart.left(), chart.bottom()),
            Pos2::new(chart.right(), chart.bottom()),
        ],
        Stroke::new(1.0, rgba(255, 255, 255, 16)),
    );
    for fraction in [0.5f32, 1.0] {
        let y = chart.bottom() - chart.height() * fraction;
        dashed_h(
            painter,
            chart.left(),
            chart.right(),
            y,
            rgba(255, 255, 255, 12),
        );
    }
    let threshold = chart.bottom() - chart.height() * 0.8;
    dashed_h(
        painter,
        chart.left(),
        chart.right(),
        threshold,
        rgba(180, 105, 110, 90),
    );
    text(
        painter,
        Pos2::new(chart.right(), threshold - 8.0),
        Align2::RIGHT_CENTER,
        "80%",
        F_CAPTION,
        rgba(180, 105, 110, 150),
    );

    let timeline = history.timeline();
    let (filled, first_ts, last_ts, _) = history.stats();
    let (Some(first_ts), Some(last_ts)) = (first_ts, last_ts) else {
        draw_axis(painter, chart, 0.0, 0.0, 0.0);
        return None;
    };
    let first = first_ts as f64;
    let last = last_ts as f64;
    let span = (last - first).max(1.0);

    if filled <= 1 {
        if let Some(load) = names
            .iter()
            .find_map(|name| history.load_at(name, first_ts))
        {
            let y = chart.bottom() - chart.height() * theme::clamp_pct(load) / 100.0;
            dashed_h(
                painter,
                chart.left(),
                chart.right(),
                y,
                rgba(255, 255, 255, 58),
            );
            painter.circle_filled(
                Pos2::new(chart.left(), y),
                2.4,
                rgba(251, 113, 133, 210),
            );
        }
        draw_axis(painter, chart, first, (first + last) * 0.5, last);
        return None;
    }

    let min_window = 60.0_f64.min(span);
    let max_zoom = ((span / min_window).min(CHART_MAX_ZOOM as f64)).max(1.0) as f32;
    if !view.initialized {
        view.initialized = true;
        let target = (RECENT_VIEW_SEC as f64).min(span).max(min_window);
        view.zoom = ((span / target).clamp(1.0, max_zoom as f64)) as f32;
        view.offset = 0.0;
    }
    view.zoom = view.zoom.clamp(1.0, max_zoom);
    let mut window = ((span / view.zoom as f64).clamp(min_window, span)) as f32;
    let max_offset = ((span - window as f64).max(0.0)) as f32;
    view.offset = view.offset.clamp(0.0, max_offset);
    let mut start = window_start(first, last, window as f64, view.offset as f64);
    let mut end = start + window as f64;

    let response = ui.interact(
        chart,
        ui.id().with("disk-history-chart"),
        Sense::click_and_drag(),
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
    if response.dragged_by(PointerButton::Primary) {
        let delta = response.drag_delta().x as f64;
        if delta.abs() > 0.01 && window as f64 + 0.01 < span {
            view.offset = ((view.offset as f64
                + delta / chart.width() as f64 * window as f64)
                .clamp(0.0, max_offset as f64)) as f32;
            start = window_start(first, last, window as f64, view.offset as f64);
            end = start + window as f64;
            ui.ctx().request_repaint();
        }
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    }
    if response.hovered() {
        let scroll = ui.ctx().input(|input| input.raw_scroll_delta.y);
        if scroll.abs() > 0.01 && span > min_window {
            let old_zoom = view.zoom;
            let new_zoom = (old_zoom * (scroll * 0.0035).exp()).clamp(1.0, max_zoom);
            if (new_zoom - old_zoom).abs() > 0.001 {
                let anchor = response
                    .hover_pos()
                    .map(|pos| ((pos.x - chart.left()) / chart.width()).clamp(0.0, 1.0) as f64)
                    .unwrap_or(0.5);
                let next_window = (span / new_zoom as f64).clamp(min_window, span);
                let data_anchor = start + anchor * window as f64;
                let next_start = (data_anchor - anchor * next_window)
                    .clamp(first, (last - next_window).max(first));
                view.zoom = new_zoom;
                view.offset = (last - next_window - next_start)
                    .clamp(0.0, (span - next_window).max(0.0)) as f32;
                window = next_window as f32;
                start = next_start;
                end = start + window as f64;
                ui.ctx().request_repaint();
            }
        }
    }

    if names.is_empty() {
        draw_axis(painter, chart, start, start + window as f64 * 0.5, end);
        return None;
    }

    let hovered = if row_focus.is_some() || response.dragged() {
        None
    } else {
        response
            .hover_pos()
            .and_then(|pointer| chart_line_hover(chart, pointer, names, history, &timeline, start, window))
    };
    let focus = row_focus.or(hovered);

    let now = crate::history::now_secs() as i64;
    let first_index = timeline.partition_point(|ts| (*ts as f64) < start - 2.0);
    let last_index = timeline.partition_point(|ts| (*ts as f64) <= end + 2.0);
    let visible_samples = last_index.saturating_sub(first_index);
    let draw_dots = visible_samples <= 600;
    let dot_radius = if visible_samples > 300 { 1.0 } else { 1.35 };
    let clipped = painter.with_clip_rect(chart);
    for (index, name) in names.iter().enumerate() {
        let color = DISK_COLORS[index % DISK_COLORS.len()];
        let (width, alpha) = match focus {
            Some(target) if target == index => (3.0, 255),
            Some(_) => (1.1, 50),
            None => (1.5, 215),
        };
        let stroke = Stroke::new(width, rgba(color.r(), color.g(), color.b(), alpha));
        let mut points: Vec<Pos2> = Vec::new();
        let mut previous: Option<i64> = None;
        for &ts in &timeline[first_index..last_index] {
            if previous.is_some_and(|previous| gap_too_large(previous, ts, now)) {
                flush_segment(&clipped, &points, stroke);
                points.clear();
            }
            let Some(load) = history.load_at(name, ts) else {
                flush_segment(&clipped, &points, stroke);
                points.clear();
                previous = None;
                continue;
            };
            let x = chart.left()
                + ((ts as f64 - start) / window as f64 * chart.width() as f64) as f32;
            let y = chart.bottom() - chart.height() * theme::clamp_pct(load) / 100.0;
            points.push(Pos2::new(x, y));
            if draw_dots {
                clipped.circle_filled(Pos2::new(x, y), dot_radius, stroke.color);
            }
            previous = Some(ts);
        }
        flush_segment(&clipped, &points, stroke);
    }

    if timeline.len() > 1 {
        for peak in history.peaks(3, 80.0) {
            let position = peak.ts as f64;
            if position < start || position > end {
                continue;
            }
            let Some(load) = peak.load else { continue };
            let x = chart.left()
                + ((position - start) / window as f64 * chart.width() as f64) as f32;
            let y = chart.bottom() - chart.height() * theme::clamp_pct(load) / 100.0;
            clipped.line_segment(
                [Pos2::new(x, y), Pos2::new(x, chart.bottom())],
                Stroke::new(1.0, rgba(255, 255, 255, 28)),
            );
            clipped.circle_filled(Pos2::new(x, y), 2.6, rgba(251, 113, 133, 235));
        }
    }

    draw_axis(painter, chart, start, start + window as f64 * 0.5, end);
    hovered
}

fn window_start(first: f64, last: f64, window: f64, offset: f64) -> f64 {
    (last - window - offset).clamp(first, (last - window).max(first))
}

fn gap_too_large(previous: i64, current: i64, now: i64) -> bool {
    let gap = current - previous;
    let bucket_step = previous % BUCKET_SEC == 0 && current % BUCKET_SEC == 0;
    if previous >= now - RECENT_SEC {
        gap > 60 && !(bucket_step && gap <= BUCKET_SEC * 3 / 2)
    } else {
        gap > BUCKET_SEC * 3 / 2
    }
}

fn flush_segment(painter: &Painter, points: &[Pos2], stroke: Stroke) {
    if points.len() > 1 {
        painter.add(egui::Shape::line(points.to_vec(), stroke));
    } else if let Some(point) = points.first() {
        painter.circle_filled(*point, 1.4, stroke.color);
    }
}

fn chart_line_hover(
    chart: Rect,
    pointer: Pos2,
    names: &[String],
    history: &DiskHistory,
    timeline: &[i64],
    start: f64,
    window: f32,
) -> Option<usize> {
    if timeline.is_empty()
        || pointer.x < chart.left()
        || pointer.x > chart.right()
        || pointer.y < chart.top() - 8.0
        || pointer.y > chart.bottom() + 8.0
    {
        return None;
    }
    let time = start
        + (pointer.x - chart.left()) as f64 / chart.width().max(1.0) as f64 * window as f64;
    let right = timeline
        .partition_point(|ts| (*ts as f64) <= time)
        .min(timeline.len() - 1);
    let left = right.saturating_sub(1);
    let left_ts = timeline[left] as f64;
    let right_ts = timeline[right] as f64;
    let frac = if right_ts > left_ts {
        ((time - left_ts) / (right_ts - left_ts)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut best: Option<(usize, f32)> = None;
    for (index, name) in names.iter().enumerate() {
        let a = history.load_at(name, timeline[left]);
        let b = history.load_at(name, timeline[right]);
        let load = match (a, b) {
            (Some(a), Some(b)) => a + (b - a) * frac as f32,
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => continue,
        };
        if load.is_nan() {
            continue;
        }
        let y = chart.bottom() - chart.height() * theme::clamp_pct(load) / 100.0;
        let distance = (y - pointer.y).abs();
        if distance <= 8.0 && best.map_or(true, |(_, closest)| distance < closest) {
            best = Some((index, distance));
        }
    }
    best.map(|(index, _)| index)
}

fn draw_axis(
    painter: &Painter,
    chart: Rect,
    start: f64,
    middle: f64,
    end: f64,
) {
    let labels = [
        axis_label(start.round() as i64),
        axis_label(middle.round() as i64),
        axis_label(end.round() as i64),
    ];
    for (index, label) in labels.iter().enumerate() {
        let x = chart.left() + chart.width() * index as f32 * 0.5;
        let (pos, align) = match index {
            0 => (Pos2::new(x, chart.bottom() + 12.5), Align2::LEFT_CENTER),
            2 => (Pos2::new(x, chart.bottom() + 12.5), Align2::RIGHT_CENTER),
            _ => (
                Pos2::new(x, chart.bottom() + 12.5),
                Align2::CENTER_CENTER,
            ),
        };
        text(painter, pos, align, label, F_CAPTION, rgba(98, 109, 129, 255));
    }
}

fn axis_label(stamp: i64) -> String {
    if stamp == 0 {
        return "等待采样".to_string();
    }
    let seconds = (crate::history::now_secs() - stamp as f64).max(0.0);
    if seconds < 60.0 {
        "现在".to_string()
    } else if seconds < 3600.0 {
        format!("{:.0} 分钟前", seconds / 60.0)
    } else if seconds < 86400.0 {
        format!("{:.1} 小时前", seconds / 3600.0)
    } else {
        format!("{:.1} 天前", seconds / 86400.0)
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
    let inner = rect.width() - pad * 2.0;
    text(
        painter,
        Pos2::new(rect.left() + pad, label_top + 7.0),
        Align2::LEFT_CENTER,
        "高负载归因",
        F_CAPTION,
        Color32::from_rgb(150, 160, 178),
    );
    let visible: Vec<&HistoryPoint> = peaks.iter().filter(|row| row.load.is_some()).collect();
    if visible.is_empty() {
        text(
            painter,
            Pos2::new(rect.left() + pad, label_top + 30.0),
            Align2::LEFT_CENTER,
            "暂无 ≥80% 的磁盘高负载记录",
            F_CAPTION,
            rgba(255, 255, 255, 60),
        );
        return;
    }
    let entries: Vec<AppEntry> = visible
        .iter()
        .filter(|row| !row.app.is_empty())
        .map(|row| AppEntry {
            name: row.app.clone(),
            pid: row.pid,
            ..Default::default()
        })
        .collect();
    icons.resolve(ctx, entries.iter());

    for (index, row) in visible.iter().take(3).enumerate() {
        let top = label_top + 20.0 + index as f32 * 22.0;
        let disk_index = row
            .disk
            .chars()
            .next()
            .map(|ch| ch as usize)
            .unwrap_or(0)
            % DISK_COLORS.len();
        let color = DISK_COLORS[disk_index];
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(rect.left() + pad, top + 3.0),
                Vec2::new(2.5, 14.0),
            ),
            egui::CornerRadius::same(2),
            rgba(color.r(), color.g(), color.b(), 190),
        );
        let app_text = if row.app.is_empty() {
            "未归因（系统 IO）".to_string()
        } else {
            theme::nice_name(&row.app)
        };
        let icon_rect = Rect::from_min_size(
            Pos2::new(rect.left() + pad + 8.0, top + 3.5),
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
            message.push_str(" · ");
            message.push_str(&cause);
        }
        let text_w = inner - 120.0;
        text(
            painter,
            Pos2::new(rect.left() + pad + 26.0, top + 10.0),
            Align2::LEFT_CENTER,
            &elide(painter, &message, F_APP, text_w),
            F_APP,
            APP_TEXT,
        );
        text(
            painter,
            Pos2::new(rect.right() - pad, top + 10.0),
            Align2::RIGHT_CENTER,
            &ago(row.ts),
            F_CAPTION,
            DIM_SOFT,
        );
    }
}

fn peak_cause(row: &HistoryPoint) -> String {
    let read = row.read.max(0.0);
    let write = row.write.max(0.0);
    let queue = row.queue.max(0.0);
    if read <= 0.0 && write <= 0.0 {
        return String::new();
    }
    let mut text = if write >= read * 1.5 && write > 0.0 {
        format!("写入 {}", theme::fmt_rate(write))
    } else if read >= write * 1.5 && read > 0.0 {
        format!("读取 {}", theme::fmt_rate(read))
    } else {
        format!("读写 {}", theme::fmt_rate(read + write))
    };
    if queue >= 0.5 {
        if queue < 10.0 {
            text.push_str(&format!(" · 队列 {queue:.1}"));
        } else {
            text.push_str(&format!(" · 队列 {queue:.0}"));
        }
    }
    text
}

fn ago(stamp: i64) -> String {
    let seconds = (crate::history::now_secs() - stamp as f64).max(0.0);
    if seconds < 3600.0 {
        format!("{:.0} 分钟前", seconds / 60.0)
    } else if seconds < 86400.0 {
        format!("{:.1} 小时前", seconds / 3600.0)
    } else {
        format!("{:.1} 天前", seconds / 86400.0)
    }
}
