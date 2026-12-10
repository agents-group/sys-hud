use crate::model::AppEntry;
use crate::winapi;
use crossbeam_channel::{unbounded, Receiver, Sender};
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use windows::core::PCWSTR;
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
use windows::Win32::UI::WindowsAndMessaging::DestroyIcon;

pub struct Icons {
    textures: HashMap<String, Option<TextureHandle>>,
    pending: HashSet<String>,
    requests: Sender<IconRequest>,
    results: Receiver<IconResult>,
}

struct IconRequest {
    name: String,
    pid: u32,
}

type IconResult = (String, Option<(usize, usize, Vec<u8>)>);

impl Icons {
    pub fn new(ctx: egui::Context) -> Self {
        let (requests, request_rx) = unbounded::<IconRequest>();
        let (result_tx, results) = unbounded::<IconResult>();
        let worker_ctx = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("syshud-icons".to_string())
            .spawn(move || {
                while let Ok(request) = request_rx.recv() {
                    let pixels =
                        winapi::process_exe(request.pid).and_then(|path| extract_icon(&path));
                    if result_tx.send((request.name, pixels)).is_err() {
                        break;
                    }
                    worker_ctx.request_repaint();
                    std::thread::sleep(Duration::from_millis(50));
                }
            });
        Self {
            textures: HashMap::new(),
            pending: HashSet::new(),
            requests,
            results,
        }
    }

    pub fn get(&self, name: &str) -> Option<&TextureHandle> {
        self.textures.get(name).and_then(|value| value.as_ref())
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        self.drain(ctx);
    }

    pub fn resolve<'a>(&mut self, ctx: &egui::Context, apps: impl Iterator<Item = &'a AppEntry>) {
        self.drain(ctx);
        let mut seen = HashSet::new();
        for app in apps {
            if app.name.is_empty()
                || self.textures.contains_key(&app.name)
                || self.pending.contains(&app.name)
                || self.pending.len() >= 64
            {
                continue;
            }
            if !seen.insert(app.name.as_str()) {
                continue;
            }
            if self
                .requests
                .send(IconRequest {
                    name: app.name.clone(),
                    pid: app.pid,
                })
                .is_ok()
            {
                self.pending.insert(app.name.clone());
            }
        }
    }

    fn drain(&mut self, ctx: &egui::Context) {
        while let Ok((name, pixels)) = self.results.try_recv() {
            self.pending.remove(&name);
            let texture = pixels.map(|(width, height, data)| {
                let image = ColorImage::from_rgba_unmultiplied([width, height], &data);
                ctx.load_texture(format!("icon:{name}"), image, TextureOptions::LINEAR)
            });
            self.textures.insert(name, texture);
        }
    }
}

fn extract_icon(path: &str) -> Option<(usize, usize, Vec<u8>)> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut info = SHFILEINFOW::default();
    let result = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut info),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if result == 0 || info.hIcon.is_invalid() {
        return None;
    }
    let icon = info.hIcon;
    let pixels = unsafe { icon_to_rgba(icon) };
    unsafe {
        let _ = DestroyIcon(icon);
    }
    pixels
}

unsafe fn icon_to_rgba(
    icon: windows::Win32::UI::WindowsAndMessaging::HICON,
) -> Option<(usize, usize, Vec<u8>)> {
    let mut icon_info = windows::Win32::UI::WindowsAndMessaging::ICONINFO::default();
    if windows::Win32::UI::WindowsAndMessaging::GetIconInfo(icon, &mut icon_info).is_err() {
        return None;
    }
    let color = icon_info.hbmColor;
    let mask = icon_info.hbmMask;
    if color.is_invalid() {
        if !mask.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(mask.0));
        }
        return None;
    }
    let mut bitmap = BITMAP::default();
    let copied = GetObjectW(
        HGDIOBJ(color.0),
        std::mem::size_of::<BITMAP>() as i32,
        Some(&mut bitmap as *mut _ as *mut core::ffi::c_void),
    );
    if copied == 0 {
        let _ = DeleteObject(HGDIOBJ(color.0));
        if !mask.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(mask.0));
        }
        return None;
    }
    let width = bitmap.bmWidth.max(1) as usize;
    let height = bitmap.bmHeight.max(1) as usize;
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut buffer = vec![0u8; width * height * 4];
    let dc = GetDC(None);
    let lines = GetDIBits(
        dc,
        color,
        0,
        height as u32,
        Some(buffer.as_mut_ptr() as *mut core::ffi::c_void),
        &mut info,
        DIB_RGB_COLORS,
    );
    let _ = ReleaseDC(None, dc);
    let _ = DeleteObject(HGDIOBJ(color.0));
    if !mask.is_invalid() {
        let _ = DeleteObject(HGDIOBJ(mask.0));
    }
    if lines == 0 {
        return None;
    }

    let mut any_alpha = false;
    for pixel in buffer.chunks_exact_mut(4) {
        let blue = pixel[0];
        let green = pixel[1];
        let red = pixel[2];
        let alpha = pixel[3];
        pixel[0] = red;
        pixel[1] = green;
        pixel[2] = blue;
        if alpha != 0 {
            any_alpha = true;
        }
    }
    if !any_alpha {
        for pixel in buffer.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
    }
    Some((width, height, buffer))
}
