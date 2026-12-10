use std::sync::atomic::{AtomicIsize, Ordering};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    GetLastError, BOOL, HANDLE, HWND, POINT, RECT, ERROR_ALREADY_EXISTS, WAIT_OBJECT_0,
};
use windows::Win32::System::Threading::{
    CreateEventW, OpenEventW, OpenProcess, QueryFullProcessImageNameW, SetEvent,
    WaitForSingleObject, EVENT_MODIFY_STATE, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetCursorPos, GetWindowLongPtrW, GetWindowRect, SetLayeredWindowAttributes,
    SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_NOTOPMOST, HWND_TOPMOST, LWA_ALPHA,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT,
};
use windows::Win32::Foundation::COLORREF;
use windows::Win32::Graphics::Dwm::{
    DwmEnableBlurBehindWindow, DWM_BLURBEHIND, DWM_BB_BLURREGION, DWM_BB_ENABLE,
};
use windows::Win32::Graphics::Gdi::{
    CreateRectRgn, CreateRoundRectRgn, DeleteObject, GetMonitorInfoW, MonitorFromPoint,
    MonitorFromWindow, SetWindowRgn, HGDIOBJ, HRGN, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTONULL,
};

use crate::sysinfo::wide;

pub fn local_hms() -> String {
    let time = unsafe { GetLocalTime() };
    format!("{:02}:{:02}:{:02}", time.wHour, time.wMinute, time.wSecond)
}

pub fn find_window(title: &str) -> Option<HWND> {
    let name = wide(title);
    unsafe { FindWindowW(PCWSTR::null(), PCWSTR(name.as_ptr())) }
        .ok()
        .filter(|hwnd| !hwnd.is_invalid())
}

pub fn set_position(hwnd: HWND, x: i32, y: i32) {
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

pub fn set_click_through(hwnd: HWND, enabled: bool) {
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let style = if enabled {
            style | WS_EX_TRANSPARENT.0 as isize | WS_EX_LAYERED.0 as isize | WS_EX_NOACTIVATE.0 as isize
        } else {
            style
                & !(WS_EX_TRANSPARENT.0 as isize)
                & !(WS_EX_NOACTIVATE.0 as isize)
        };
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style);
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

pub fn mark_tool_window(hwnd: HWND) {
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(
            hwnd,
            GWL_EXSTYLE,
            style | WS_EX_TOOLWINDOW.0 as isize,
        );
    }
}

pub fn set_topmost(hwnd: HWND, enabled: bool) {
    unsafe {
        let target = if enabled { HWND_TOPMOST } else { HWND_NOTOPMOST };
        let _ = SetWindowPos(
            hwnd,
            target,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

pub fn set_alpha(hwnd: HWND, alpha: f32) {
    let value = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if style & WS_EX_LAYERED.0 as isize == 0 {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize);
        }
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), value, LWA_ALPHA);
    }
}

/// Restores the per-pixel transparency winit sets up at window creation and
/// clips the window to a rounded rectangle. Resizing a layered GL window can
/// leave the area outside the card composited as an opaque black rectangle, so
/// this is re-applied once the panel has settled at its final size.
pub fn apply_panel_surface(hwnd: HWND, alpha: f32) {
    unsafe {
        // The opening animation clips the window to a hard 1-bit region.
        // Drop it once the panel has settled so the rounded card keeps its
        // per-pixel alpha ramp instead of a stair-stepped edge.
        SetWindowRgn(hwnd, HRGN::default(), BOOL(1));
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if style & WS_EX_LAYERED.0 as isize == 0 {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize);
        }

        let empty = CreateRectRgn(0, 0, -1, -1);
        let behind = DWM_BLURBEHIND {
            dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION,
            fEnable: true.into(),
            hRgnBlur: empty,
            fTransitionOnMaximized: false.into(),
        };
        let _ = DwmEnableBlurBehindWindow(hwnd, &behind);
        let _ = DeleteObject(HGDIOBJ(empty.0));

        let value = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), value, LWA_ALPHA);
    }
}

pub fn set_rounded_region(hwnd: HWND, width: f32, height: f32, radius: f32) {
    unsafe {
        let radius = radius
            .min(width / 2.0)
            .min(height / 2.0)
            .max(0.0);
        let diameter = (radius * 2.0).round() as i32;
        let region = CreateRoundRectRgn(
            0,
            0,
            width.round() as i32 + 1,
            height.round() as i32 + 1,
            diameter,
            diameter,
        );
        SetWindowRgn(hwnd, region, BOOL(1));
    }
}

pub fn clear_panel_surface(hwnd: HWND) {
    unsafe {
        SetWindowRgn(hwnd, HRGN::default(), BOOL(1));
    }
}

pub fn cursor_pos() -> (i32, i32) {
    let mut point = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut point);
    }
    (point.x, point.y)
}

pub fn window_rect(hwnd: HWND) -> Option<(i32, i32, i32, i32)> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }.ok()?;
    Some((rect.left, rect.top, rect.right, rect.bottom))
}

pub fn work_area(hwnd: HWND) -> Option<(i32, i32, i32, i32)> {
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if monitor.is_invalid() {
            return None;
        }
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        let rect = info.rcWork;
        Some((rect.left, rect.top, rect.right, rect.bottom))
    }
}

pub fn point_on_screen(x: i32, y: i32) -> bool {
    let monitor = unsafe {
        MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL)
    };
    !monitor.is_invalid()
}

pub fn point_in_window(hwnd: HWND) -> bool {
    let Some((left, top, right, bottom)) = window_rect(hwnd) else {
        return false;
    };
    let (x, y) = cursor_pos();
    x >= left && x < right && y >= top && y < bottom
}

pub fn process_exe(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = vec![0u16; 1024];
        let mut size = buffer.len() as u32;
        let result = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buffer.as_mut_ptr()),
            &mut size,
        );
        let _ = windows::Win32::Foundation::CloseHandle(handle);
        if result.is_err() {
            return None;
        }
        buffer.truncate(size as usize);
        Some(String::from_utf16_lossy(&buffer))
    }
}

static SHOW_EVENT: AtomicIsize = AtomicIsize::new(0);

pub fn acquire_instance(name: &str) -> bool {
    let wide_name = wide(name);
    unsafe {
        let handle = match CreateEventW(None, false, false, PCWSTR(wide_name.as_ptr())) {
            Ok(handle) => handle,
            Err(_) => return true,
        };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(other) = OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(wide_name.as_ptr())) {
                let _ = SetEvent(other);
                let _ = windows::Win32::Foundation::CloseHandle(other);
            }
            let _ = windows::Win32::Foundation::CloseHandle(handle);
            return false;
        }
        SHOW_EVENT.store(handle.0 as isize, Ordering::Relaxed);
        true
    }
}

pub fn spawn_show_listener(ctx: eframe::egui::Context) {
    let raw = SHOW_EVENT.load(Ordering::Relaxed);
    if raw == 0 {
        return;
    }
    std::thread::spawn(move || {
        let handle = HANDLE(raw as *mut core::ffi::c_void);
        loop {
            let result = unsafe { WaitForSingleObject(handle, 400) };
            if result == WAIT_OBJECT_0 {
                crate::app::request_show();
                ctx.request_repaint();
            }
        }
    });
}
