use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId};
use std::sync::Arc;

pub const BOLD: &str = "bold";

pub fn bold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

pub const TEXT: Color32 = Color32::from_rgb(233, 238, 247);
pub const TEXT_SOFT: Color32 = Color32::from_rgb(195, 204, 219);
pub const DIM: Color32 = Color32::from_rgb(124, 135, 155);
pub const DIM_SOFT: Color32 = Color32::from_rgb(111, 122, 141);
pub const FAINT: Color32 = Color32::from_rgba_premultiplied(64, 64, 64, 64);
pub const CARD_BORDER: Color32 = Color32::from_rgba_premultiplied(20, 20, 20, 20);
pub const CARD_TOP: Color32 = Color32::from_rgba_premultiplied(23, 28, 38, 248);
pub const CARD_BOTTOM: Color32 = Color32::from_rgba_premultiplied(12, 15, 21, 252);
pub const PANEL_BG: Color32 = Color32::from_rgba_premultiplied(15, 19, 26, 250);
pub const CARD_BG: Color32 = Color32::from_rgba_premultiplied(20, 25, 34, 236);
pub const CARD_BG_SOFT: Color32 = Color32::from_rgba_premultiplied(24, 29, 40, 220);
pub const TRACK: Color32 = Color32::from_rgba_premultiplied(17, 17, 17, 17);

pub const GREEN_C1: Color32 = Color32::from_rgb(34, 197, 94);
pub const GREEN_C2: Color32 = Color32::from_rgb(74, 222, 128);
pub const GREEN_TONE: Color32 = Color32::from_rgb(99, 230, 164);
pub const AMBER_C1: Color32 = Color32::from_rgb(245, 158, 11);
pub const AMBER_C2: Color32 = Color32::from_rgb(251, 191, 36);
pub const AMBER_TONE: Color32 = Color32::from_rgb(253, 194, 92);
pub const RED_C1: Color32 = Color32::from_rgb(239, 68, 68);
pub const RED_C2: Color32 = Color32::from_rgb(251, 113, 133);
pub const RED_TONE: Color32 = Color32::from_rgb(255, 132, 148);

pub const CPU_TAG: Color32 = Color32::from_rgb(110, 168, 255);
pub const GPU_TAG: Color32 = Color32::from_rgb(79, 209, 197);
pub const MEM_TAG: Color32 = Color32::from_rgb(185, 140, 255);
pub const DISK_TAG: Color32 = Color32::from_rgb(226, 168, 96);

pub const CORE_GREEN: Color32 = Color32::from_rgb(111, 122, 141);
pub const CORE_AMBER: Color32 = Color32::from_rgb(170, 141, 96);
pub const CORE_RED: Color32 = Color32::from_rgb(180, 105, 110);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Green,
    Amber,
    Red,
}

impl State {
    pub fn colors(self) -> (Color32, Color32, Color32) {
        match self {
            Self::Green => (GREEN_C1, GREEN_C2, GREEN_TONE),
            Self::Amber => (AMBER_C1, AMBER_C2, AMBER_TONE),
            Self::Red => (RED_C1, RED_C2, RED_TONE),
        }
    }

    pub fn tone(self) -> Color32 {
        self.colors().2
    }
}

pub fn thresholds(kind: &str) -> (f32, f32) {
    match kind {
        "cpu" => (70.0, 88.0),
        "gpu" => (75.0, 90.0),
        "mem" => (80.0, 92.0),
        _ => (80.0, 92.0),
    }
}

pub fn state_for(kind: &str, pct: f32) -> State {
    let (warn, danger) = thresholds(kind);
    if pct >= danger {
        State::Red
    } else if pct >= warn {
        State::Amber
    } else {
        State::Green
    }
}

pub fn clamp_pct(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 100.0)
    } else {
        0.0
    }
}

pub fn fmt_pct(value: f32) -> String {
    if !value.is_finite() {
        return "--".into();
    }
    if value >= 10.0 || value <= 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

pub fn fmt_gb(num_bytes: u64) -> String {
    format!("{:.2}", num_bytes as f64 / (1024.0 * 1024.0 * 1024.0))
}

pub fn fmt_size_pair(free: u64, total: u64) -> String {
    let gib = 1024.0 * 1024.0 * 1024.0;
    if total == 0 {
        return "--".into();
    }
    let free_gb = free as f64 / gib;
    let total_gb = total as f64 / gib;
    if total_gb >= 1000.0 {
        format!("{:.0}G/{:.2}T", free_gb, total_gb / 1024.0)
    } else {
        format!("{:.0}G/{:.0}G", free_gb, total_gb)
    }
}

pub fn fmt_rate(bytes_per_sec: f64) -> String {
    if bytes_per_sec >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.1}GB/s", bytes_per_sec / (1024.0 * 1024.0 * 1024.0))
    } else if bytes_per_sec >= 1024.0 * 1024.0 {
        format!("{:.0}MB/s", bytes_per_sec / (1024.0 * 1024.0))
    } else if bytes_per_sec >= 1024.0 {
        format!("{:.0}KB/s", bytes_per_sec / 1024.0)
    } else {
        format!("{bytes_per_sec:.0}B/s")
    }
}

pub fn nice_name(name: &str) -> String {
    let key = name.trim().to_lowercase();
    if key.is_empty() {
        return "—".into();
    }
    let mapped = match key.as_str() {
        "chrome" => Some("Chrome"),
        "msedge" => Some("Edge"),
        "msedgewebview2" => Some("Edge WebView"),
        "firefox" => Some("Firefox"),
        "code" | "vscode" => Some("VS Code"),
        "cursor" => Some("Cursor"),
        "chatgpt" => Some("ChatGPT"),
        "codex" => Some("Codex"),
        "explorer" => Some("资源管理器"),
        "dwm" => Some("桌面窗口管理器"),
        "system" => Some("System"),
        "svchost" => Some("服务主机"),
        "taskmgr" => Some("任务管理器"),
        "startmenuexperiencehost" => Some("开始菜单"),
        "textinputhost" => Some("输入法"),
        "msmpeng" => Some("Defender"),
        "nvcontainer" => Some("NVIDIA"),
        "rtkauduservice64" => Some("Realtek 音频"),
        "audiodg" => Some("音频设备"),
        "windowsterminal" | "wt" => Some("Windows Terminal"),
        "python" | "pythonw" => Some("Python"),
        "node" => Some("Node.js"),
        "electron" => Some("Electron"),
        "steam" => Some("Steam"),
        "steamwebhelper" => Some("Steam"),
        "wechat" | "weixin" => Some("微信"),
        "qq" | "qqnt" => Some("QQ"),
        "dingtalk" => Some("钉钉"),
        "wemeetapp" => Some("腾讯会议"),
        "spotify" => Some("Spotify"),
        "discord" => Some("Discord"),
        "cloudmusic" => Some("网易云音乐"),
        "wps" => Some("WPS"),
        "winword" => Some("Word"),
        "excel" => Some("Excel"),
        "notepad" => Some("记事本"),
        "searchhost" => Some("搜索"),
        "syshud" | "syshud-rust" => Some("SysHUD"),
        "devenv" => Some("Visual Studio"),
        "idea64" => Some("IntelliJ IDEA"),
        "pycharm64" => Some("PyCharm"),
        _ => None,
    };
    if let Some(value) = mapped {
        return value.into();
    }
    let base = key.split(':').next().unwrap_or(&key);
    let base = base.strip_suffix(".exe").unwrap_or(base);
    let mut chars = base.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => "—".into(),
    }
}

pub fn shorten_gpu_name(name: &str) -> String {
    if name.trim().is_empty() {
        return "GPU".into();
    }
    let mut text = name.trim().to_string();
    for prefix in ["NVIDIA GeForce ", "AMD Radeon ", "Intel(R) "] {
        if let Some(rest) = text.strip_prefix(prefix) {
            text = rest.to_string();
        }
    }
    text.replace("(R)", "").trim().to_string()
}

pub fn is_system_process(name: &str) -> bool {
    matches!(
        name.trim().to_lowercase().as_str(),
        "system"
            | "system idle process"
            | "memory compression"
            | "vmmem"
            | "vmmemwsl"
            | "wmiprvse"
            | "syshud"
            | "syshud-rust"
            | "registry"
            | "secure system"
            | "smss"
            | "csrss"
            | "wininit"
            | "services"
            | "lsass"
            | "fontdrvhost"
            | "wudfhost"
            | "idle"
    )
}

pub fn mem_type_name(code: u32) -> String {
    match code {
        20 => "DDR".into(),
        21 | 22 => "DDR2".into(),
        24 => "DDR3".into(),
        26 => "DDR4".into(),
        27 => "LPDDR".into(),
        28 => "LPDDR2".into(),
        29 => "LPDDR3".into(),
        30 => "LPDDR4".into(),
        34 => "DDR5".into(),
        35 => "LPDDR5".into(),
        _ => "内存".into(),
    }
}

pub fn elide(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let mut result: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    result.push('…');
    result
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let candidates = [
        ("cjk", r"C:\Windows\Fonts\msyh.ttc", 0u32, false),
        ("segoe", r"C:\Windows\Fonts\segoeui.ttf", 0u32, false),
        ("bold-cjk", r"C:\Windows\Fonts\msyhbd.ttc", 0u32, true),
        ("bold-latin", r"C:\Windows\Fonts\seguisb.ttf", 0u32, true),
    ];
    let mut bold_family: Vec<String> = Vec::new();
    for (name, path, index, bold) in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let mut data = FontData::from_owned(bytes);
            data.index = index;
            fonts.font_data.insert(name.to_owned(), Arc::new(data));
            if bold {
                bold_family.push(name.to_owned());
                continue;
            }
            if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
                family.insert(0, name.to_owned());
            }
            if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
                family.push(name.to_owned());
            }
        }
    }
    let proportional = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    bold_family.extend(proportional);
    fonts
        .families
        .insert(FontFamily::Name(BOLD.into()), bold_family);
    ctx.set_fonts(fonts);
}

