use crate::config::Config;
use crate::sysinfo::wide;
use crossbeam_channel::Sender;
use eframe::egui;
use std::cell::{Cell, RefCell};
use std::fs::File;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{mpsc, Arc, OnceLock};
use std::thread;
use std::time::Duration;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, KillTimer, LoadIconW, LoadImageW,
    PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SetForegroundWindow,
    SetTimer, ShowWindow, TrackPopupMenu, TranslateMessage, HICON, IDI_APPLICATION, IMAGE_ICON,
    LR_LOADFROMFILE, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, SW_SHOWNOACTIVATE,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_CLOSE, WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP,
    WM_NULL, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_TOOLWINDOW, WS_OVERLAPPED,
};

const TRAY_CALLBACK: u32 = WM_APP + 1;
const TRAY_UID: u32 = 1;
const SINGLE_CLICK_TIMER: usize = 1;
const SINGLE_CLICK_DELAY_MS: u32 = 230;
const ID_OPEN: u32 = 1001;
const ID_HUD: u32 = 1002;
const ID_PASSTHROUGH: u32 = 1003;
const ID_QUIT: u32 = 1099;

#[derive(Debug, Clone)]
pub enum TrayEvent {
    Menu(String),
    Click,
    DoubleClick,
}

struct TrayShared {
    tx: Sender<TrayEvent>,
    ctx: egui::Context,
    hud: AtomicBool,
    passthrough: AtomicBool,
    icon: AtomicIsize,
}

pub struct TrayState {
    hwnd: isize,
    shared: Arc<TrayShared>,
    handle: Option<thread::JoinHandle<()>>,
}

thread_local! {
    static SHARED: RefCell<Option<Arc<TrayShared>>> = const { RefCell::new(None) };
    static SUPPRESS_CLICK_UP: Cell<bool> = const { Cell::new(false) };
}

impl TrayState {
    pub fn create(cfg: &Config, ctx: &egui::Context, tx: Sender<TrayEvent>) -> Option<Self> {
        let shared = Arc::new(TrayShared {
            tx,
            ctx: ctx.clone(),
            hud: AtomicBool::new(cfg.show_hud),
            passthrough: AtomicBool::new(cfg.passthrough),
            icon: AtomicIsize::new(0),
        });
        let (ready_tx, ready_rx) = mpsc::channel::<Result<isize, String>>();
        let thread_shared = shared.clone();
        let handle = match thread::Builder::new()
            .name("syshud-tray".to_string())
            .spawn(move || tray_thread(thread_shared, ready_tx))
        {
            Ok(handle) => handle,
            Err(error) => {
                trace(&format!("tray thread spawn failed: {error}"));
                return None;
            }
        };
        match ready_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(hwnd)) => Some(Self {
                hwnd,
                shared,
                handle: Some(handle),
            }),
            Ok(Err(error)) => {
                trace(&format!("tray create failed: {error}"));
                None
            }
            Err(error) => {
                trace(&format!("tray create timed out: {error}"));
                None
            }
        }
    }

    pub fn sync(&self, cfg: &Config) {
        self.shared.hud.store(cfg.show_hud, Ordering::Relaxed);
        self.shared
            .passthrough
            .store(cfg.passthrough, Ordering::Relaxed);
    }
}

impl Drop for TrayState {
    fn drop(&mut self) {
        unsafe {
            let _ = PostMessageW(
                HWND(self.hwnd as *mut core::ffi::c_void),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            );
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn tray_thread(shared: Arc<TrayShared>, ready: mpsc::Sender<Result<isize, String>>) {
    unsafe {
        let module = match GetModuleHandleW(None) {
            Ok(module) => module,
            Err(error) => {
                let _ = ready.send(Err(format!("GetModuleHandleW failed: {error}")));
                return;
            }
        };
        let instance = HINSTANCE(module.0);
        let class_name = w!("SysHUDTrayWindow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            lpszClassName: class_name,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            let error = GetLastError();
            if error.0 != 1410 {
                let _ = ready.send(Err(format!("RegisterClassW failed: {error:?}")));
                return;
            }
        }
        let hwnd = match CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class_name,
            w!("SysHUD Tray"),
            WS_OVERLAPPED,
            -32000,
            -32000,
            1,
            1,
            None,
            None,
            instance,
            None,
        ) {
            Ok(hwnd) => hwnd,
            Err(error) => {
                let _ = ready.send(Err(format!("CreateWindowExW failed: {error}")));
                return;
            }
        };
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        SHARED.with(|slot| *slot.borrow_mut() = Some(shared));
        let icon = load_icon();
        trace(&format!(
            "tray icon valid={} hicon=0x{:X}",
            !icon.is_invalid(),
            icon.0 as usize
        ));
        SHARED.with(|slot| {
            if let Some(shared) = slot.borrow().as_ref() {
                shared.icon.store(icon.0 as isize, Ordering::Relaxed);
            }
        });
        let mut data = notify_data(hwnd, icon);
        let full_size = data.cbSize;
        if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
            let full_error = GetLastError();
            data.cbSize = nid_v1_size();
            if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
                let error = GetLastError();
                SHARED.with(|slot| *slot.borrow_mut() = None);
                let _ = DestroyWindow(hwnd);
                let _ = ready.send(Err(format!(
                    "Shell_NotifyIconW(NIM_ADD) failed: full_size={full_size} full={full_error:?} v1_size={} v1={error:?}",
                    data.cbSize
                )));
                return;
            }
            trace(&format!(
                "tray registered with v1 size {} (full size {full_size} failed: {full_error:?})",
                data.cbSize
            ));
        } else {
            trace(&format!("tray registered with full size {full_size}"));
        }
        promote_tray_icon();
        let _ = ready.send(Ok(hwnd.0 as isize));

        let mut message = MSG::default();
        loop {
            let result = GetMessageW(&mut message, None, 0, 0);
            if result.0 <= 0 {
                break;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }

        let data = notify_data(hwnd, icon);
        let _ = Shell_NotifyIconW(NIM_DELETE, &data);
        if !icon.is_invalid() {
            let _ = DestroyIcon(icon);
        }
        SHARED.with(|slot| *slot.borrow_mut() = None);
    }
}

unsafe extern "system" fn wndproc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    static TASKBAR_CREATED: OnceLock<u32> = OnceLock::new();
    let taskbar_created =
        *TASKBAR_CREATED.get_or_init(|| RegisterWindowMessageW(w!("TaskbarCreated")));
    if taskbar_created != 0 && message == taskbar_created {
        let shared = SHARED.with(|slot| slot.borrow().clone());
        if let Some(shared) = shared {
            let raw = shared.icon.load(Ordering::Relaxed);
            let icon = HICON(raw as *mut core::ffi::c_void);
            let data = notify_data(hwnd, icon);
            let _ = Shell_NotifyIconW(NIM_ADD, &data);
            shared.ctx.request_repaint();
        }
        return LRESULT(0);
    }
    match message {
        TRAY_CALLBACK => {
            let shared = SHARED.with(|slot| slot.borrow().clone());
            if let Some(shared) = shared {
                let event = (lparam.0 & 0xFFFF) as u32;
                match event {
                    WM_LBUTTONUP => {
                        let suppressed = SUPPRESS_CLICK_UP.with(|flag| flag.replace(false));
                        if !suppressed {
                            let timer = SetTimer(
                                hwnd,
                                SINGLE_CLICK_TIMER,
                                SINGLE_CLICK_DELAY_MS,
                                None,
                            );
                            if timer == 0 {
                                send_event(&shared, TrayEvent::Click);
                            }
                        }
                    }
                    WM_LBUTTONDBLCLK => {
                        let _ = KillTimer(hwnd, SINGLE_CLICK_TIMER);
                        SUPPRESS_CLICK_UP.with(|flag| flag.set(true));
                        send_event(&shared, TrayEvent::DoubleClick);
                    }
                    WM_RBUTTONUP => {
                        let _ = KillTimer(hwnd, SINGLE_CLICK_TIMER);
                        show_menu(hwnd, &shared);
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == SINGLE_CLICK_TIMER {
                let _ = KillTimer(hwnd, SINGLE_CLICK_TIMER);
                let shared = SHARED.with(|slot| slot.borrow().clone());
                if let Some(shared) = shared {
                    send_event(&shared, TrayEvent::Click);
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(hwnd, SINGLE_CLICK_TIMER);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

fn send_event(shared: &TrayShared, event: TrayEvent) {
    let _ = shared.tx.send(event);
    shared.ctx.request_repaint();
}

unsafe fn show_menu(hwnd: HWND, shared: &TrayShared) {
    let Ok(menu) = CreatePopupMenu() else {
        return;
    };
    let _ = AppendMenuW(menu, MF_STRING, ID_OPEN as usize, w!("打开监控中心"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let hud = shared.hud.load(Ordering::Relaxed);
    let passthrough = shared.passthrough.load(Ordering::Relaxed);
    let hud_flags = MF_STRING | if hud { MF_CHECKED } else { MF_UNCHECKED };
    let pass_flags = MF_STRING
        | if passthrough {
            MF_CHECKED
        } else {
            MF_UNCHECKED
        };
    let _ = AppendMenuW(menu, hud_flags, ID_HUD as usize, w!("显示悬浮窗"));
    let _ = AppendMenuW(
        menu,
        pass_flags,
        ID_PASSTHROUGH as usize,
        w!("穿透模式"),
    );
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, ID_QUIT as usize, w!("退出"));

    let mut point = POINT::default();
    let _ = GetCursorPos(&mut point);
    let _ = SetForegroundWindow(hwnd);
    let command = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        point.x,
        point.y,
        0,
        hwnd,
        None,
    )
    .0 as u32;
    let _ = DestroyMenu(menu);
    let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));

    let id = match command {
        ID_OPEN => Some("open"),
        ID_HUD => Some("hud"),
        ID_PASSTHROUGH => Some("passthrough"),
        ID_QUIT => Some("quit"),
        _ => None,
    };
    if let Some(id) = id {
        send_event(shared, TrayEvent::Menu(id.to_string()));
    }
}

fn notify_data(hwnd: HWND, icon: HICON) -> NOTIFYICONDATAW {
    let mut flags = NIF_MESSAGE | NIF_TIP;
    if !icon.is_invalid() {
        flags |= NIF_ICON;
    }
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_UID,
        uFlags: flags,
        uCallbackMessage: TRAY_CALLBACK,
        hIcon: icon,
        ..Default::default()
    };
    copy_wide(&mut data.szTip, "SysHUD · 桌面硬件监控");
    data
}

fn nid_v1_size() -> u32 {
    (std::mem::offset_of!(NOTIFYICONDATAW, szTip) + std::mem::size_of::<[u16; 128]>()) as u32
}

fn copy_wide(dst: &mut [u16], text: &str) {
    let encoded: Vec<u16> = text
        .encode_utf16()
        .take(dst.len().saturating_sub(1))
        .collect();
    dst[..encoded.len()].copy_from_slice(&encoded);
    dst[encoded.len()] = 0;
}

fn promote_tray_icon() {
    let marker = crate::sysinfo::data_dir().join(".tray-promoted");
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let exe = exe.to_string_lossy().to_lowercase();
    if let Ok(previous) = std::fs::read_to_string(&marker) {
        if previous.trim() == exe {
            return;
        }
    }
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    for _ in 0..3 {
        let Ok(root) = hkcu.open_subkey_with_flags(
            "Control Panel\\NotifyIconSettings",
            KEY_READ | KEY_WRITE,
        ) else {
            return;
        };
        for name in root.enum_keys().flatten() {
            let Ok(key) = root.open_subkey_with_flags(&name, KEY_READ | KEY_WRITE) else {
                continue;
            };
            let Ok(path) = key.get_value::<String, _>("ExecutablePath") else {
                continue;
            };
            if path.to_lowercase() != exe {
                continue;
            }
            if key.get_value::<u32, _>("IsPromoted").unwrap_or(0) == 1 {
                let _ = std::fs::write(&marker, exe.as_bytes());
                return;
            }
            if let Err(error) = key.set_value("IsPromoted", &1u32) {
                trace(&format!("tray promote failed: {error}"));
                return;
            }
            let _ = std::fs::write(&marker, exe.as_bytes());
            return;
        }
        thread::sleep(Duration::from_millis(80));
    }
}

fn load_icon() -> HICON {
    let (rgba, width, height) = icon_rgba();
    let path = crate::sysinfo::data_dir().join("tray.ico");
    if let Ok(file) = File::create(&path) {
        use image::ImageEncoder;
        let encoder = image::codecs::ico::IcoEncoder::new(file);
        if encoder
            .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
            .is_ok()
        {
            let path = wide(path.to_string_lossy().as_ref());
            if let Ok(handle) = unsafe {
                LoadImageW(
                    None,
                    PCWSTR(path.as_ptr()),
                    IMAGE_ICON,
                    width as i32,
                    height as i32,
                    LR_LOADFROMFILE,
                )
            } {
                return HICON(handle.0);
            }
        }
    }
    unsafe { LoadIconW(None, IDI_APPLICATION).unwrap_or_default() }
}

fn trace(message: &str) {
    let path = crate::sysinfo::data_dir().join("app.log");
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        use std::io::Write;
        let _ = writeln!(file, "{message}");
    }
}

pub fn icon_rgba() -> (Vec<u8>, u32, u32) {
    const SIZE: u32 = 32;
    let mut data = vec![0u8; (SIZE * SIZE * 4) as usize];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let distance = rounded_rect_distance(px, py, 1.5, 1.5, 29.0, 29.0, 7.0);
            let coverage = (0.5 - distance).clamp(0.0, 1.0);
            if coverage <= 0.0 {
                continue;
            }
            let t = (py - 1.5) / 29.0;
            let r = (58.0 + (16.0 - 58.0) * t) as u8;
            let g = (63.0 + (18.0 - 63.0) * t) as u8;
            let b = (74.0 + (23.0 - 74.0) * t) as u8;
            let index = ((y * SIZE + x) * 4) as usize;
            data[index] = r;
            data[index + 1] = g;
            data[index + 2] = b;
            data[index + 3] = (coverage * 255.0).round() as u8;
        }
    }
    let bars = [(8u32, 8u32, 16u32), (13, 8, 20), (18, 8, 24)];
    for (row, (y, x0, x1)) in bars.iter().enumerate() {
        let height = 3u32;
        for yy in *y..(*y + height) {
            for xx in *x0..*x1 {
                let index = ((yy * SIZE + xx) * 4) as usize;
                let alpha = if row == 2 { 220 } else { 245 };
                data[index] = 245;
                data[index + 1] = 250;
                data[index + 2] = 255;
                data[index + 3] = alpha;
            }
        }
    }
    (data, SIZE, SIZE)
}

fn rounded_rect_distance(
    px: f32,
    py: f32,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    radius: f32,
) -> f32 {
    let cx = (left + right) * 0.5;
    let cy = (top + bottom) * 0.5;
    let hx = (right - left) * 0.5 - radius;
    let hy = (bottom - top) * 0.5 - radius;
    let qx = (px - cx).abs() - hx;
    let qy = (py - cy).abs() - hy;
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - radius
}
