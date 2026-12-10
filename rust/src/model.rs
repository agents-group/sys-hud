use crate::theme::{clamp_pct, is_system_process, state_for};

#[derive(Clone, Debug, Default)]
pub struct Metrics {
    pub cpu_model: String,
    pub cpu: f32,
    pub cores: u32,
    pub per_core: Vec<f32>,
    pub mem_total: u64,
    pub mem_used: u64,
    pub gpu_fallback: f32,
    pub gpu: Option<GpuInfo>,
    pub disks: Vec<DiskStat>,
    pub apps: Vec<AppEntry>,
    pub mem_hw: Option<MemHw>,
    pub timestamp_ms: u64,
    pub sample_ms: u64,
}

#[derive(Clone, Debug, Default)]
pub struct GpuInfo {
    pub name: String,
    pub util: f32,
    pub used_mb: u64,
    pub total_mb: u64,
}

#[derive(Clone, Debug, Default)]
pub struct DiskStat {
    pub name: String,
    pub total: u64,
    pub free: u64,
    pub load: f32,
    pub read: f64,
    pub write: f64,
    pub queue: f32,
}

#[derive(Clone, Debug, Default)]
pub struct AppEntry {
    pub name: String,
    pub cpu: f32,
    pub mem: u64,
    pub gpu: f32,
    pub io: f64,
    pub io_read: f64,
    pub io_write: f64,
    pub pid: u32,
}

#[derive(Clone, Debug, Default)]
pub struct MemHw {
    pub count: u32,
    pub speed: u32,
    pub mem_type: u32,
}

impl Metrics {
    pub fn mem_pct(&self) -> f32 {
        if self.mem_total == 0 {
            0.0
        } else {
            clamp_pct(self.mem_used as f32 / self.mem_total as f32 * 100.0)
        }
    }

    pub fn gpu_pct(&self) -> f32 {
        self.gpu
            .as_ref()
            .map(|gpu| clamp_pct(gpu.util))
            .unwrap_or_else(|| clamp_pct(self.gpu_fallback))
    }

    pub fn pct_for(&self, kind: &str) -> f32 {
        match kind {
            "cpu" => clamp_pct(self.cpu),
            "gpu" => self.gpu_pct(),
            "mem" => self.mem_pct(),
            _ => 0.0,
        }
    }

    pub fn top(&self, kind: &str, count: usize) -> Vec<&AppEntry> {
        let mut ranked: Vec<(&AppEntry, f32)> = self
            .apps
            .iter()
            .filter(|app| !is_system_process(&app.name))
            .filter_map(|app| {
                let value = match kind {
                    "cpu" => app.cpu,
                    "gpu" => app.gpu,
                    "mem" => app.mem as f32,
                    _ => 0.0,
                };
                let minimum = match kind {
                    "cpu" => 0.05,
                    "gpu" => 0.1,
                    "mem" => 1024.0 * 1024.0,
                    _ => 0.0,
                };
                (value >= minimum).then_some((app, value))
            })
            .collect();
        ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        ranked.into_iter().take(count).map(|(app, _)| app).collect()
    }

    pub fn disk_used_pct(disk: &DiskStat) -> f32 {
        if disk.total == 0 {
            0.0
        } else {
            clamp_pct((disk.total.saturating_sub(disk.free)) as f32 / disk.total as f32 * 100.0)
        }
    }

    pub fn disk_state(disk: &DiskStat) -> crate::theme::State {
        state_for("disk", Self::disk_used_pct(disk))
    }
}

