use crate::model::{AppEntry, DiskStat, GpuInfo, MemHw, Metrics};
use crate::nvml::Nvml;
use crate::pdh::{Counter, Query};
use crate::procs::ProcSampler;
use crate::sysinfo;
use eframe::egui;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub struct SamplerHandle {
    stop: Arc<AtomicBool>,
    interval_ms: Arc<AtomicU64>,
}

impl SamplerHandle {
    pub fn set_interval(&self, interval_ms: u64) {
        self.interval_ms.store(interval_ms.max(500), Ordering::Relaxed);
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for SamplerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn spawn(
    ctx: egui::Context,
    interval_ms: u64,
    shared: Arc<Mutex<Option<Metrics>>>,
) -> SamplerHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let interval = Arc::new(AtomicU64::new(interval_ms.max(500)));
    let thread_stop = stop.clone();
    let thread_interval = interval.clone();
    std::thread::spawn(move || {
        let mut native: Option<NativeSampler> = None;
        while !thread_stop.load(Ordering::Relaxed) {
            if native.is_none() {
                native = NativeSampler::new();
            }
            let Some(sampler) = native.as_mut() else {
                std::thread::sleep(Duration::from_secs(5));
                continue;
            };
            match sampler.sample() {
                Ok(metrics) => {
                    if let Ok(mut slot) = shared.lock() {
                        *slot = Some(metrics);
                    }
                    ctx.request_repaint();
                }
                Err(_) => {
                    native = None;
                }
            }
            let wait = thread_interval.load(Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(wait));
        }
    });
    SamplerHandle { stop, interval_ms: interval }
}

pub fn probe(samples: usize) {
    let mut native = match NativeSampler::new() {
        Some(native) => native,
        None => {
            println!("sampler init failed");
            return;
        }
    };
    for index in 0..samples {
        match native.sample() {
            Ok(metrics) => {
                println!(
                    "#{index} cpu={:.1} cores={} per_core={} mem={:.2}/{:.2}G gpu={:?} disks={} apps={} sample_ms={}",
                    metrics.cpu,
                    metrics.cores,
                    metrics.per_core.len(),
                    metrics.mem_used as f64 / 1024.0 / 1024.0 / 1024.0,
                    metrics.mem_total as f64 / 1024.0 / 1024.0 / 1024.0,
                    metrics.gpu.as_ref().map(|gpu| (gpu.name.clone(), gpu.util, gpu.used_mb, gpu.total_mb)),
                    metrics.disks.len(),
                    metrics.apps.len(),
                    metrics.sample_ms
                );
                for disk in metrics.disks.iter().take(5) {
                    println!(
                        "  disk {} {:.0}/{:.0}G load={:.1} read={:.0} write={:.0} q={:.2}",
                        disk.name,
                        disk.free as f64 / 1024.0 / 1024.0 / 1024.0,
                        disk.total as f64 / 1024.0 / 1024.0 / 1024.0,
                        disk.load,
                        disk.read,
                        disk.write,
                        disk.queue
                    );
                }
                for app in metrics.apps.iter().take(5) {
                    println!(
                        "  app {} cpu={:.1} mem={:.2}G gpu={:.1} io={:.0}",
                        app.name,
                        app.cpu,
                        app.mem as f64 / 1024.0 / 1024.0 / 1024.0,
                        app.gpu,
                        app.io
                    );
                }
            }
            Err(_) => println!("#{index} sample failed"),
        }
        std::thread::sleep(Duration::from_millis(1500));
    }
}

struct NativeSampler {
    query: Query,
    cpu_all: Counter,
    procs: ProcSampler,
    gpu_engine: Option<Counter>,
    disk_time: Option<Counter>,
    disk_read: Option<Counter>,
    disk_write: Option<Counter>,
    disk_queue: Option<Counter>,
    nvml: Option<Nvml>,
    gpu_name: String,
    mem_hw: Option<MemHw>,
    cpu_model: String,
    cores: usize,
}

#[derive(Default)]
struct AppAgg {
    name: String,
    cpu: f32,
    mem: u64,
    gpu: f32,
    io: f64,
    io_read: f64,
    io_write: f64,
    pid: u32,
    best_mem: u64,
    score: f32,
}

impl NativeSampler {
    fn new() -> Option<Self> {
        let query = Query::open()?;
        let cpu_all = query.add(r"\Processor(*)\% Processor Time")?;
        let gpu_engine = query.add(r"\GPU Engine(*)\Utilization Percentage");
        let disk_time = query.add(r"\LogicalDisk(*)\% Disk Time");
        let disk_read = query.add(r"\LogicalDisk(*)\Disk Read Bytes/sec");
        let disk_write = query.add(r"\LogicalDisk(*)\Disk Write Bytes/sec");
        let disk_queue = query.add(r"\LogicalDisk(*)\Avg. Disk Queue Length");

        query.collect();
        std::thread::sleep(Duration::from_millis(150));
        query.collect();

        let nvml = Nvml::new();
        let procs = ProcSampler::new()?;
        let gpu_name = nvml
            .as_ref()
            .and_then(|nvml| nvml.query().map(|info| info.name))
            .unwrap_or_else(sysinfo::gpu_name_fallback);

        Some(Self {
            query,
            cpu_all,
            procs,
            gpu_engine,
            disk_time,
            disk_read,
            disk_write,
            disk_queue,
            nvml,
            gpu_name,
            mem_hw: sysinfo::mem_hw(),
            cpu_model: sysinfo::cpu_model(),
            cores: std::thread::available_parallelism()
                .map(|value| value.get())
                .unwrap_or(1),
        })
    }

    fn sample(&mut self) -> Result<Metrics, ()> {
        let started = Instant::now();
        if !self.query.collect() {
            return Err(());
        }
        self.cores = std::thread::available_parallelism()
            .map(|value| value.get())
            .unwrap_or(self.cores.max(1));

        let cpu_rows = self.cpu_all.read();
        let mut cpu = 0.0f32;
        let mut cores: Vec<(u32, f32)> = Vec::new();
        for (name, value) in cpu_rows {
            if name.eq_ignore_ascii_case("_Total") {
                cpu = value as f32;
            } else if let Ok(index) = name.parse::<u32>() {
                cores.push((index, value as f32));
            }
        }
        cores.sort_by_key(|item| item.0);
        let per_core: Vec<f32> = cores
            .into_iter()
            .map(|(_, value)| value.clamp(0.0, 100.0))
            .collect();

        let (mem_total, mem_used) = sysinfo::memory_status();

        let proc_samples = self.procs.sample(self.cores);
        let mut apps: HashMap<String, AppAgg> = HashMap::new();
        let mut pid_to_name: HashMap<u32, String> = HashMap::new();
        for sample in proc_samples {
            let base = sample.name;
            if base.is_empty() || base.eq_ignore_ascii_case("Idle") {
                continue;
            }
            let key = base.to_ascii_lowercase();
            let entry = apps.entry(key).or_insert_with(|| AppAgg {
                name: base.clone(),
                ..Default::default()
            });
            entry.cpu += sample.cpu;
            entry.mem = entry.mem.saturating_add(sample.mem);
            entry.io += sample.io;
            entry.io_read += sample.io_read;
            entry.io_write += sample.io_write;
            if sample.mem >= entry.best_mem {
                entry.best_mem = sample.mem;
                entry.pid = sample.pid;
            }
            if sample.pid > 0 {
                pid_to_name.insert(sample.pid, base.clone());
            }
        }

        let mut gpu_fallback = 0.0f32;
        if let Some(counter) = self.gpu_engine {
            let mut pid_gpu: HashMap<u32, f32> = HashMap::new();
            let mut engines: HashMap<String, f32> = HashMap::new();
            for (instance, value) in counter.read() {
                if value <= 0.0 {
                    continue;
                }
                if let Some(pid) = parse_gpu_pid(&instance) {
                    *pid_gpu.entry(pid).or_default() += value as f32;
                }
                let key = instance
                    .find("luid_")
                    .map(|index| instance[index..].to_string())
                    .unwrap_or(instance);
                *engines.entry(key).or_default() += value as f32;
            }
            for (pid, value) in pid_gpu {
                if let Some(name) = pid_to_name.get(&pid) {
                    if let Some(app) = apps.get_mut(&name.to_ascii_lowercase()) {
                        app.gpu += value.min(100.0);
                    }
                }
            }
            gpu_fallback = engines
                .values()
                .copied()
                .fold(0.0f32, f32::max)
                .min(100.0);
        }

        let disk_load = self
            .disk_time
            .map(|counter| to_map(counter.read()))
            .unwrap_or_default();
        let disk_read = self
            .disk_read
            .map(|counter| to_map(counter.read()))
            .unwrap_or_default();
        let disk_write = self
            .disk_write
            .map(|counter| to_map(counter.read()))
            .unwrap_or_default();
        let disk_queue = self
            .disk_queue
            .map(|counter| to_map(counter.read()))
            .unwrap_or_default();

        let disks: Vec<DiskStat> = sysinfo::volumes()
            .into_iter()
            .map(|(name, total, free)| DiskStat {
                load: disk_load.get(&name).copied().unwrap_or(0.0).clamp(0.0, 100.0) as f32,
                read: disk_read.get(&name).copied().unwrap_or(0.0).max(0.0),
                write: disk_write.get(&name).copied().unwrap_or(0.0).max(0.0),
                queue: disk_queue.get(&name).copied().unwrap_or(0.0).max(0.0) as f32,
                name,
                total,
                free,
            })
            .collect();

        let mut list: Vec<AppAgg> = apps.into_values().collect();
        for app in &mut list {
            app.cpu = app.cpu.min(100.0);
            app.gpu = app.gpu.min(100.0);
            app.score = app.cpu + app.gpu + (app.mem as f32 / 1024.0 / 1024.0 / 1024.0) * 2.0;
        }
        list.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let apps: Vec<AppEntry> = list
            .into_iter()
            .take(40)
            .filter(|app| app.score >= 0.05 || app.mem >= 50 * 1024 * 1024)
            .map(|app| AppEntry {
                name: app.name,
                cpu: round1(app.cpu),
                mem: app.mem,
                gpu: round1(app.gpu),
                io: app.io,
                io_read: app.io_read,
                io_write: app.io_write,
                pid: app.pid,
            })
            .collect();

        let gpu = self
            .nvml
            .as_ref()
            .and_then(|nvml| nvml.query())
            .or_else(|| {
                (gpu_fallback > 0.0).then(|| GpuInfo {
                    name: self.gpu_name.clone(),
                    util: gpu_fallback,
                    used_mb: 0,
                    total_mb: 0,
                })
            });

        let timestamp_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis() as u64)
            .unwrap_or(0);

        Ok(Metrics {
            cpu_model: self.cpu_model.clone(),
            cpu: round1(cpu.clamp(0.0, 100.0)),
            cores: self.cores as u32,
            per_core,
            mem_total,
            mem_used,
            gpu_fallback,
            gpu,
            disks,
            apps,
            mem_hw: self.mem_hw.clone(),
            timestamp_ms,
            sample_ms: started.elapsed().as_millis() as u64,
        })
    }
}

fn to_map(rows: Vec<(String, f64)>) -> HashMap<String, f64> {
    rows.into_iter().collect()
}

fn base_name(instance: &str) -> String {
    instance
        .split('#')
        .next()
        .unwrap_or(instance)
        .trim()
        .to_string()
}

fn parse_gpu_pid(instance: &str) -> Option<u32> {
    let rest = instance.strip_prefix("pid_")?;
    let end = rest.find('_')?;
    rest[..end].parse::<u32>().ok()
}

fn round1(value: f32) -> f32 {
    (value * 10.0).round() / 10.0
}

