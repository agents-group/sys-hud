use libloading::Library;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::time::Instant;

const SYSTEM_PROCESS_INFORMATION: u32 = 5;
const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC000_0004u32 as i32;

type NtQueryFn = unsafe extern "system" fn(u32, *mut c_void, u32, *mut u32) -> i32;

#[derive(Clone, Debug, Default)]
pub struct ProcSample {
    pub pid: u32,
    pub name: String,
    pub cpu: f32,
    pub mem: u64,
    pub io: f64,
    pub io_read: f64,
    pub io_write: f64,
}

#[derive(Clone, Copy, Default)]
struct PrevCounters {
    cpu_ticks: u64,
    io_read: u64,
    io_write: u64,
    io_other: u64,
}

pub struct ProcSampler {
    _ntdll: Library,
    query: NtQueryFn,
    previous: HashMap<u32, PrevCounters>,
    last_time: Option<Instant>,
}

impl ProcSampler {
    pub fn new() -> Option<Self> {
        let library = unsafe { Library::new("ntdll.dll") }.ok()?;
        let query: NtQueryFn = unsafe {
            let symbol: libloading::Symbol<NtQueryFn> =
                library.get(b"NtQuerySystemInformation\0").ok()?;
            *symbol
        };
        Some(Self {
            _ntdll: library,
            query,
            previous: HashMap::new(),
            last_time: None,
        })
    }

    pub fn sample(&mut self, cores: usize) -> Vec<ProcSample> {
        let now = Instant::now();
        let elapsed = self
            .last_time
            .map(|time| now.duration_since(time).as_secs_f64())
            .unwrap_or(0.0)
            .max(0.05);
        self.last_time = Some(now);

        let buffer = match self.read_table() {
            Some(buffer) => buffer,
            None => return Vec::new(),
        };
        let mut result = Vec::new();
        let mut raw_first: Vec<(u32, usize, String)> = Vec::new();
        let mut seen = HashSet::new();
        let base_ptr = buffer.as_ptr();
        let length = buffer.len();
        let mut offset = 0usize;
        while offset + 256 <= length {
            unsafe {
                let entry = base_ptr.add(offset);
                let next_offset = *(entry as *const u32) as usize;
                let pid = *(entry.add(80) as *const usize) as u32;
                if raw_first.len() < 12 {
                    let name_length = *(entry.add(56) as *const u16) as usize;
                    let name_buffer = *(entry.add(64) as *const *const u16);
                    let raw_name = if name_buffer.is_null() || name_length == 0 {
                        String::new()
                    } else {
                        String::from_utf16_lossy(std::slice::from_raw_parts(
                            name_buffer,
                            name_length / 2,
                        ))
                    };
                    raw_first.push((pid, next_offset, raw_name));
                }
                if pid == 0 {
                    if next_offset == 0 {
                        break;
                    }
                    offset += next_offset;
                    continue;
                }
                let user = *(entry.add(40) as *const i64) as u64;
                let kernel = *(entry.add(48) as *const i64) as u64;
                let cpu_ticks = user.saturating_add(kernel);

                let name_length = *(entry.add(56) as *const u16) as usize;
                let name_buffer = *(entry.add(64) as *const *const u16);
                let raw_name = if name_buffer.is_null() || name_length == 0 {
                    String::new()
                } else {
                    let slice = std::slice::from_raw_parts(name_buffer, name_length / 2);
                    String::from_utf16_lossy(slice)
                };
                let name = process_name(&raw_name);

                let working_set_private = *(entry.add(8) as *const usize) as u64;
                let private_pages = *(entry.add(200) as *const usize) as u64;
                let mem = if working_set_private > 0 {
                    working_set_private
                } else {
                    private_pages
                };

                let io_read = *(entry.add(232) as *const i64) as u64;
                let io_write = *(entry.add(240) as *const i64) as u64;
                let io_other = *(entry.add(248) as *const i64) as u64;

                seen.insert(pid);
                let previous = self.previous.insert(
                    pid,
                    PrevCounters {
                        cpu_ticks,
                        io_read,
                        io_write,
                        io_other,
                    },
                );
                let (cpu, read_rate, write_rate, total_rate) = match previous {
                    Some(prev) if elapsed > 0.0 => {
                        let cpu_delta =
                            cpu_ticks.saturating_sub(prev.cpu_ticks) as f64 / 10_000_000.0;
                        let cpu_pct = cpu_delta / elapsed / cores.max(1) as f64 * 100.0;
                        let read = io_read.saturating_sub(prev.io_read) as f64 / elapsed;
                        let write = io_write.saturating_sub(prev.io_write) as f64 / elapsed;
                        let other = io_other.saturating_sub(prev.io_other) as f64 / elapsed;
                        (
                            cpu_pct.clamp(0.0, 100.0) as f32,
                            read.max(0.0),
                            write.max(0.0),
                            (read + write + other).max(0.0),
                        )
                    }
                    _ => (0.0, 0.0, 0.0, 0.0),
                };

                result.push(ProcSample {
                    pid,
                    name,
                    cpu,
                    mem,
                    io: total_rate,
                    io_read: read_rate,
                    io_write: write_rate,
                });

                if next_offset == 0 {
                    break;
                }
                offset += next_offset;
            }
        }
        self.previous.retain(|pid, _| seen.contains(pid));
        if std::env::var_os("SYSHUD_DEBUG").is_some() {
            let mut names: HashMap<String, usize> = HashMap::new();
            for sample in &result {
                *names.entry(sample.name.clone()).or_default() += 1;
            }
            let mut names: Vec<(String, usize)> = names.into_iter().collect();
            names.sort_by(|a, b| b.1.cmp(&a.1));
            println!(
                "proc entries={} unique={} top={:?}",
                result.len(),
                names.len(),
                &names[..names.len().min(12)]
            );
            println!(
                "first={:?}",
                result
                    .iter()
                    .take(15)
                    .map(|sample| (sample.pid, sample.name.clone()))
                    .collect::<Vec<_>>()
            );
            println!(
                "last={:?}",
                result
                    .iter()
                    .rev()
                    .take(5)
                    .map(|sample| (sample.pid, sample.name.clone()))
                    .collect::<Vec<_>>()
            );
            println!("raw_first={raw_first:?}");
        }
        result
    }

    fn read_table(&self) -> Option<Vec<u8>> {
        let mut size = 1_048_576u32;
        for _ in 0..5 {
            let mut buffer = vec![0u8; size as usize];
            let mut needed = 0u32;
            let status = unsafe {
                (self.query)(
                    SYSTEM_PROCESS_INFORMATION,
                    buffer.as_mut_ptr() as *mut c_void,
                    size,
                    &mut needed,
                )
            };
            if status == 0 {
                return Some(buffer);
            }
            if status != STATUS_INFO_LENGTH_MISMATCH {
                return None;
            }
            size = needed.max(size.saturating_mul(2)).saturating_add(65_536);
        }
        None
    }
}

fn process_name(raw: &str) -> String {
    let name = raw
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(raw)
        .trim_matches('\0')
        .trim();
    name.strip_suffix(".exe")
        .or_else(|| name.strip_suffix(".EXE"))
        .unwrap_or(name)
        .to_string()
}

