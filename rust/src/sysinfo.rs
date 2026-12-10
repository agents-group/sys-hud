use crate::model::MemHw;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::OnceLock;
use windows::core::PCWSTR;
use windows::Win32::Foundation::RECT;
use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives,
};
use windows::Win32::System::SystemInformation::{
    GetSystemFirmwareTable, GlobalMemoryStatusEx, FIRMWARE_TABLE_PROVIDER, MEMORYSTATUSEX,
};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_SET_VALUE};
use winreg::RegKey;

static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn data_dir() -> PathBuf {
    DATA_DIR
        .get_or_init(|| {
            let mut candidates: Vec<PathBuf> = Vec::new();
            if let Some(base) = std::env::var_os("APPDATA") {
                candidates.push(PathBuf::from(base).join("SysHUD-Rust"));
            }
            if let Some(base) = std::env::var_os("LOCALAPPDATA") {
                candidates.push(PathBuf::from(base).join("SysHUD-Rust"));
            }
            if let Ok(exe) = std::env::current_exe() {
                if let Some(parent) = exe.parent() {
                    candidates.push(parent.join("data"));
                }
            }
            candidates.push(PathBuf::from("data"));
            for candidate in &candidates {
                if writable(candidate) {
                    return candidate.clone();
                }
            }
            candidates
                .first()
                .cloned()
                .unwrap_or_else(|| PathBuf::from("data"))
        })
        .clone()
}

fn writable(path: &std::path::Path) -> bool {
    if std::fs::create_dir_all(path).is_err() {
        return false;
    }
    let probe = path.join(".write-test");
    if std::fs::write(&probe, b"ok").is_err() {
        return false;
    }
    let _ = std::fs::remove_file(probe);
    true
}

pub fn config_path() -> PathBuf {
    data_dir().join("config.json")
}

pub fn history_path() -> PathBuf {
    data_dir().join("disk_history.json")
}

pub fn cpu_model() -> String {
    let key = match RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")
    {
        Ok(key) => key,
        Err(_) => return "处理器".into(),
    };
    let raw: String = key.get_value("ProcessorNameString").unwrap_or_default();
    let mut text = raw
        .replace("(R)", " ")
        .replace("(TM)", " ")
        .replace("CPU", " ");
    if let Some((head, _)) = text.split_once('@') {
        text = head.to_string();
    }
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return "处理器".into();
    }
    text.chars().take(28).collect()
}

pub fn gpu_name_fallback() -> String {
    for index in 0..4 {
        let path = format!(
            r"SYSTEM\CurrentControlSet\Control\Class\{{4d36e968-e325-11ce-bfc1-08002be10318}}\{index:04}"
        );
        if let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(path) {
            if let Ok(name) = key.get_value::<String, _>("DriverDesc") {
                if !name.trim().is_empty() {
                    return name;
                }
            }
        }
    }
    "GPU".into()
}

pub fn memory_status() -> (u64, u64) {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    if unsafe { GlobalMemoryStatusEx(&mut status) }.is_err() {
        return (0, 0);
    }
    let total = status.ullTotalPhys;
    let available = status.ullAvailPhys;
    (total, total.saturating_sub(available))
}

pub fn volumes() -> Vec<(String, u64, u64)> {
    let mask = unsafe { GetLogicalDrives() };
    let mut result = Vec::new();
    for index in 0..26u32 {
        if mask & (1 << index) == 0 {
            continue;
        }
        let letter = (b'A' + index as u8) as char;
        let root = format!("{letter}:\\");
        let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
        let drive_type = unsafe { GetDriveTypeW(PCWSTR(wide.as_ptr())) };
        if drive_type != 2 && drive_type != 3 {
            continue;
        }
        let mut total = 0u64;
        let mut free = 0u64;
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                PCWSTR(wide.as_ptr()),
                None,
                Some(&mut total),
                Some(&mut free),
            )
        };
        if ok.is_ok() && total > 0 {
            result.push((format!("{letter}:"), total, free));
        }
    }
    result.sort_by(|a, b| a.0.cmp(&b.0));
    result
}

pub fn mem_hw() -> Option<MemHw> {
    let provider = FIRMWARE_TABLE_PROVIDER(0x5253_4D42);
    let size = unsafe { GetSystemFirmwareTable(provider, 0, None) };
    if size == 0 {
        return None;
    }
    let mut buffer = vec![0u8; size as usize];
    let written = unsafe { GetSystemFirmwareTable(provider, 0, Some(&mut buffer)) };
    if written == 0 {
        return None;
    }
    buffer.truncate(written as usize);
    if buffer.len() < 8 {
        return None;
    }
    let table_len = u32::from_le_bytes([buffer[4], buffer[5], buffer[6], buffer[7]]) as usize;
    if table_len < 8 || table_len > buffer.len() {
        return None;
    }
    let mut offset = 8usize;
    let mut count = 0u32;
    let mut speed = 0u32;
    let mut mem_type = 0u32;
    while offset + 4 <= table_len {
        let kind = buffer[offset];
        let length = buffer[offset + 1] as usize;
        if length < 4 || offset + length > table_len {
            break;
        }
        if kind == 127 {
            break;
        }
        if kind == 17 && length >= 0x15 {
            let raw_size = u16::from_le_bytes([buffer[offset + 0x0C], buffer[offset + 0x0D]]);
            let mut size_mb = (raw_size & 0x7FFF) as u32;
            if raw_size == 0xFFFF && length >= 0x20 {
                size_mb = u32::from_le_bytes([
                    buffer[offset + 0x1C],
                    buffer[offset + 0x1D],
                    buffer[offset + 0x1E],
                    buffer[offset + 0x1F],
                ]);
            } else if raw_size & 0x8000 != 0 {
                size_mb = (raw_size & 0x7FFF) as u32 / 1024;
            }
            if size_mb > 0 && size_mb != 0xFFFF {
                count += 1;
                let raw_speed =
                    u16::from_le_bytes([buffer[offset + 0x15], buffer[offset + 0x16]]) as u32;
                let configured = if length >= 0x22 {
                    u16::from_le_bytes([buffer[offset + 0x20], buffer[offset + 0x21]]) as u32
                } else {
                    0
                };
                let effective = if configured > 0 { configured } else { raw_speed };
                speed = speed.max(effective);
                let kind_code = buffer[offset + 0x12] as u32;
                mem_type = mem_type.max(kind_code);
            }
        }

        let mut next = offset + length;
        if next < table_len {
            while next + 1 < table_len && !(buffer[next] == 0 && buffer[next + 1] == 0) {
                next += 1;
            }
            next += 2;
        }
        if next <= offset {
            break;
        }
        offset = next;
    }
    if count == 0 {
        return None;
    }
    Some(MemHw {
        count,
        speed,
        mem_type,
    })
}

pub fn set_autostart(enabled: bool) {
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            KEY_SET_VALUE,
        )
        .ok();
    let Some(key) = key else { return };
    if enabled {
        if let Ok(exe) = std::env::current_exe() {
            let value = format!("\"{}\"", exe.display());
            let _ = key.set_value("SysHUDRust", &value);
        }
    } else {
        let _ = key.delete_value("SysHUDRust");
    }
}

pub fn window_rect(hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    let mut rect = RECT::default();
    if unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetWindowRect(
            windows::Win32::Foundation::HWND(hwnd as *mut core::ffi::c_void),
            &mut rect,
        )
    }
    .is_err()
    {
        return None;
    }
    Some((rect.left, rect.top, rect.right, rect.bottom))
}

pub fn wide(value: &str) -> Vec<u16> {
    std::ffi::OsStr::new(value)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

