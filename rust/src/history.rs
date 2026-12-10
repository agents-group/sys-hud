use crate::model::{AppEntry, DiskStat};
use crate::theme::is_system_process;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const BUCKET_SEC: i64 = 1800;
pub const MAX_BUCKETS: i64 = 336;
pub const HIGH_LOAD: f32 = 60.0;
pub const MIN_ATTR_IO: f64 = 256.0 * 1024.0;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HistItem {
    pub l: f32,
    pub a: String,
    pub p: u32,
    pub i: f64,
    pub ar: f64,
    pub aw: f64,
    pub dr: f64,
    pub dw: f64,
    pub q: f32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct HistoryFile {
    v: u32,
    buckets: BTreeMap<String, BTreeMap<String, HistItem>>,
}

#[derive(Clone, Debug, Default)]
pub struct HistoryPoint {
    pub ts: i64,
    pub load: Option<f32>,
    pub disk: String,
    pub app: String,
    pub pid: u32,
    pub io: f64,
    pub app_read: f64,
    pub app_write: f64,
    pub read: f64,
    pub write: f64,
    pub queue: f32,
}

pub struct DiskHistory {
    path: PathBuf,
    buckets: BTreeMap<i64, BTreeMap<String, HistItem>>,
    dirty: bool,
    last_save: f64,
}

impl DiskHistory {
    pub fn load(path: PathBuf) -> Self {
        let mut history = Self {
            path,
            buckets: BTreeMap::new(),
            dirty: false,
            last_save: 0.0,
        };
        if let Ok(text) = std::fs::read_to_string(&history.path) {
            if let Ok(raw) = serde_json::from_str::<HistoryFile>(&text) {
                for (key, value) in raw.buckets {
                    if let Ok(stamp) = key.parse::<i64>() {
                        history.buckets.insert(stamp, value);
                    }
                }
            }
        }
        history.prune(now_secs() as i64);
        history
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn add(&mut self, disks: &[DiskStat], apps: &[AppEntry], now: Option<f64>) {
        let stamp = now.unwrap_or_else(now_secs);
        let bucket_key = (stamp as i64 / BUCKET_SEC) * BUCKET_SEC;
        let (top_name, top_pid, top_io, top_read, top_write) = top_io(apps);
        let entry = self.buckets.entry(bucket_key).or_default();
        for disk in disks {
            if disk.name.is_empty() {
                continue;
            }
            let load = disk.load.clamp(0.0, 100.0);
            let item = entry.entry(disk.name.clone()).or_default();
            if load > item.l + 0.05 {
                item.l = (load * 10.0).round() / 10.0;
                note_disk(item, disk);
                clear_app(item);
                if !top_name.is_empty() && item.l >= HIGH_LOAD {
                    note_app(item, &top_name, top_pid, top_io, top_read, top_write);
                }
            } else if load >= HIGH_LOAD
                && load >= item.l - 0.05
                && !top_name.is_empty()
                && top_io > item.i
            {
                note_disk(item, disk);
                note_app(item, &top_name, top_pid, top_io, top_read, top_write);
            }
        }
        self.dirty = true;
        self.prune(stamp as i64);
        self.save(false);
    }

    pub fn save(&mut self, force: bool) {
        let now = now_secs();
        if !force && (!self.dirty || now - self.last_save < 120.0) {
            return;
        }
        let payload = HistoryFile {
            v: 2,
            buckets: self
                .buckets
                .iter()
                .map(|(key, value)| (key.to_string(), value.clone()))
                .collect(),
        };
        if let Some(parent) = self.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string(&payload) {
            let temp = self.path.with_extension("tmp");
            if std::fs::write(&temp, text).is_ok() {
                let _ = std::fs::rename(temp, &self.path);
            }
        }
        self.dirty = false;
        self.last_save = now;
    }

    pub fn series_for(&self, disk: &str) -> Vec<HistoryPoint> {
        self.timeline()
            .into_iter()
            .map(|ts| {
                let item = self.buckets.get(&ts).and_then(|entry| entry.get(disk));
                match item {
                    Some(item) => HistoryPoint {
                        ts,
                        load: Some(item.l),
                        disk: disk.to_string(),
                        app: item.a.clone(),
                        pid: item.p,
                        io: item.i,
                        app_read: item.ar,
                        app_write: item.aw,
                        read: item.dr,
                        write: item.dw,
                        queue: item.q,
                    },
                    None => HistoryPoint {
                        ts,
                        disk: disk.to_string(),
                        ..Default::default()
                    },
                }
            })
            .collect()
    }

    pub fn load_at(&self, disk: &str, ts: i64) -> Option<f32> {
        self.buckets
            .get(&ts)
            .and_then(|entry| entry.get(disk))
            .map(|item| item.l)
    }

    pub fn series(&self) -> Vec<HistoryPoint> {
        self.timeline()
            .into_iter()
            .map(|ts| {
                let entry = self.buckets.get(&ts);
                let best = entry.and_then(|items| {
                    items
                        .iter()
                        .max_by(|a, b| a.1.l.partial_cmp(&b.1.l).unwrap_or(std::cmp::Ordering::Equal))
                });
                match best {
                    Some((disk, item)) => HistoryPoint {
                        ts,
                        load: Some(item.l),
                        disk: disk.clone(),
                        app: item.a.clone(),
                        pid: item.p,
                        io: item.i,
                        app_read: item.ar,
                        app_write: item.aw,
                        read: item.dr,
                        write: item.dw,
                        queue: item.q,
                    },
                    None => HistoryPoint {
                        ts,
                        ..Default::default()
                    },
                }
            })
            .collect()
    }

    pub fn peaks(&self, count: usize, threshold: f32) -> Vec<HistoryPoint> {
        let mut rows: Vec<HistoryPoint> = self
            .series()
            .into_iter()
            .filter(|row| row.load.is_some_and(|load| load >= threshold))
            .collect();
        rows.sort_by(|a, b| {
            b.load
                .partial_cmp(&a.load)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.ts.cmp(&a.ts))
        });
        let mut picked: Vec<HistoryPoint> = Vec::new();
        for row in rows {
            if picked.iter().any(|other| (row.ts - other.ts).abs() <= BUCKET_SEC * 2) {
                continue;
            }
            picked.push(row);
            if picked.len() >= count {
                break;
            }
        }
        picked.sort_by_key(|row| row.ts);
        picked
    }

    pub fn seed_demo(&mut self, disks: &[DiskStat], apps: &[AppEntry]) {
        let current = (now_secs() as i64 / BUCKET_SEC) * BUCKET_SEC;
        let bases = [6.0f32, 2.0, 14.0, 76.0, 42.0, 18.0];
        for index in 0..MAX_BUCKETS {
            let stamp = current - (MAX_BUCKETS - 1 - index) * BUCKET_SEC;
            let mut entry: BTreeMap<String, HistItem> = BTreeMap::new();
            for (disk_index, disk) in disks.iter().enumerate() {
                let base = bases[disk_index.min(bases.len() - 1)];
                let phase = index as f32 * 0.19 + disk_index as f32 * 1.37;
                let burst = (phase.sin() * 0.5 + 0.5).powf(2.4) * 62.0;
                let load = (base + burst).clamp(0.0, 99.0);
                let app = if load >= 60.0 {
                    apps.get((index as usize + disk_index) % apps.len())
                } else {
                    None
                };
                let item = HistItem {
                    l: load,
                    a: app.map(|app| app.name.clone()).unwrap_or_default(),
                    p: app.map(|app| app.pid).unwrap_or(0),
                    i: app.map(|app| app.io).unwrap_or(0.0),
                    ar: app.map(|app| app.io_read).unwrap_or(0.0),
                    aw: app.map(|app| app.io_write).unwrap_or(0.0),
                    dr: disk.read * (0.4 + load as f64 / 100.0),
                    dw: disk.write * (0.4 + load as f64 / 100.0),
                    q: disk.queue * (0.3 + load / 80.0),
                };
                entry.insert(disk.name.clone(), item);
            }
            if !entry.is_empty() {
                self.buckets.insert(stamp, entry);
            }
        }
        self.dirty = true;
    }

    fn timeline(&self) -> Vec<i64> {
        let current = (now_secs() as i64 / BUCKET_SEC) * BUCKET_SEC;
        (0..MAX_BUCKETS)
            .map(|index| current - (MAX_BUCKETS - 1 - index) * BUCKET_SEC)
            .collect()
    }

    fn prune(&mut self, now: i64) {
        let oldest = (now / BUCKET_SEC - MAX_BUCKETS + 1) * BUCKET_SEC;
        self.buckets.retain(|stamp, _| *stamp >= oldest);
    }
}

fn clear_app(item: &mut HistItem) {
    item.a.clear();
    item.p = 0;
    item.i = 0.0;
    item.ar = 0.0;
    item.aw = 0.0;
}

fn note_disk(item: &mut HistItem, disk: &DiskStat) {
    item.dr = disk.read.max(0.0);
    item.dw = disk.write.max(0.0);
    item.q = (disk.queue.clamp(0.0, 999.0) * 100.0).round() / 100.0;
}

fn note_app(item: &mut HistItem, name: &str, pid: u32, io: f64, read: f64, write: f64) {
    item.a = name.to_string();
    item.p = pid;
    item.i = io.round();
    item.ar = read.max(0.0).round();
    item.aw = write.max(0.0).round();
}

fn top_io(apps: &[AppEntry]) -> (String, u32, f64, f64, f64) {
    let mut best_name = String::new();
    let mut best_pid = 0;
    let mut best_io = 0.0;
    let mut best_read = 0.0;
    let mut best_write = 0.0;
    for app in apps {
        if app.name.is_empty() || is_system_process(&app.name) {
            continue;
        }
        if app.io <= best_io {
            continue;
        }
        best_name = app.name.clone();
        best_pid = app.pid;
        best_io = app.io;
        best_read = app.io_read;
        best_write = app.io_write;
    }
    if best_io < MIN_ATTR_IO {
        return (String::new(), 0, 0.0, 0.0, 0.0);
    }
    (best_name, best_pid, best_io, best_read, best_write)
}

pub fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs_f64())
        .unwrap_or(0.0)
}

