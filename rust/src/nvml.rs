use crate::model::GpuInfo;
use libloading::Library;
use std::ffi::c_void;

#[repr(C)]
struct Utilization {
    gpu: u32,
    memory: u32,
}

#[repr(C)]
struct Memory {
    total: u64,
    free: u64,
    used: u64,
}

type InitFn = unsafe extern "C" fn() -> i32;
type ShutdownFn = unsafe extern "C" fn() -> i32;
type CountFn = unsafe extern "C" fn(*mut u32) -> i32;
type HandleFn = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
type NameFn = unsafe extern "C" fn(*mut c_void, *mut i8, u32) -> i32;
type UtilFn = unsafe extern "C" fn(*mut c_void, *mut Utilization) -> i32;
type MemFn = unsafe extern "C" fn(*mut c_void, *mut Memory) -> i32;

pub struct Nvml {
    _library: Library,
    handle: *mut c_void,
    name: String,
    shutdown: ShutdownFn,
    get_util: UtilFn,
    get_memory: MemFn,
}

impl Nvml {
    pub fn new() -> Option<Self> {
        let paths = [
            "nvml.dll".to_string(),
            r"C:\Program Files\NVIDIA Corporation\NVSMI\nvml.dll".to_string(),
        ];
        for path in paths {
            let library = match unsafe { Library::new(&path) } {
                Ok(library) => library,
                Err(_) => continue,
            };
            let init: InitFn = match unsafe { library.get(b"nvmlInit_v2\0") } {
                Ok(symbol) => *symbol,
                Err(_) => continue,
            };
            let shutdown: ShutdownFn = match unsafe { library.get(b"nvmlShutdown\0") } {
                Ok(symbol) => *symbol,
                Err(_) => continue,
            };
            let count_fn: CountFn = match unsafe { library.get(b"nvmlDeviceGetCount_v2\0") } {
                Ok(symbol) => *symbol,
                Err(_) => continue,
            };
            let handle_fn: HandleFn =
                match unsafe { library.get(b"nvmlDeviceGetHandleByIndex_v2\0") } {
                    Ok(symbol) => *symbol,
                    Err(_) => continue,
                };
            let name_fn: NameFn = match unsafe { library.get(b"nvmlDeviceGetName\0") } {
                Ok(symbol) => *symbol,
                Err(_) => continue,
            };
            let get_util: UtilFn = match unsafe { library.get(b"nvmlDeviceGetUtilizationRates\0") }
            {
                Ok(symbol) => *symbol,
                Err(_) => continue,
            };
            let get_memory: MemFn = match unsafe { library.get(b"nvmlDeviceGetMemoryInfo\0") } {
                Ok(symbol) => *symbol,
                Err(_) => continue,
            };

            if unsafe { init() } != 0 {
                continue;
            }
            let mut count = 0u32;
            if unsafe { count_fn(&mut count) } != 0 || count == 0 {
                unsafe {
                    let _ = shutdown();
                }
                continue;
            }

            let mut best: Option<(*mut c_void, String, u64)> = None;
            for index in 0..count {
                let mut handle: *mut c_void = std::ptr::null_mut();
                if unsafe { handle_fn(index, &mut handle) } != 0 || handle.is_null() {
                    continue;
                }
                let mut memory = Memory {
                    total: 0,
                    free: 0,
                    used: 0,
                };
                if unsafe { get_memory(handle, &mut memory) } != 0 {
                    continue;
                }
                let mut name_buffer = [0i8; 96];
                let name = if unsafe { name_fn(handle, name_buffer.as_mut_ptr(), 96) } == 0 {
                    unsafe { std::ffi::CStr::from_ptr(name_buffer.as_ptr()) }
                        .to_string_lossy()
                        .to_string()
                } else {
                    "NVIDIA GPU".to_string()
                };
                if best
                    .as_ref()
                    .is_none_or(|(_, _, total)| memory.total > *total)
                {
                    best = Some((handle, name, memory.total));
                }
            }

            if let Some((handle, name, _)) = best {
                return Some(Self {
                    _library: library,
                    handle,
                    name,
                    shutdown,
                    get_util,
                    get_memory,
                });
            }
            unsafe {
                let _ = shutdown();
            }
        }
        None
    }

    pub fn query(&self) -> Option<GpuInfo> {
        let mut utilization = Utilization { gpu: 0, memory: 0 };
        let mut memory = Memory {
            total: 0,
            free: 0,
            used: 0,
        };
        if unsafe { (self.get_util)(self.handle, &mut utilization) } != 0 {
            return None;
        }
        if unsafe { (self.get_memory)(self.handle, &mut memory) } != 0 {
            return None;
        }
        Some(GpuInfo {
            name: self.name.clone(),
            util: utilization.gpu.min(100) as f32,
            used_mb: memory.used / (1024 * 1024),
            total_mb: memory.total / (1024 * 1024),
        })
    }
}

impl Drop for Nvml {
    fn drop(&mut self) {
        unsafe {
            let _ = (self.shutdown)();
        }
    }
}

