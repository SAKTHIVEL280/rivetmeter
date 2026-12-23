//! Local recording and comparison. No networking or process modification.
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::Path,
};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

pub const SCHEMA: u32 = 1;
pub const MAX_SAMPLES: usize = 7200;
pub const MAX_IMPORT: u64 = 12 * 1024 * 1024;
pub const MIN_INTERVAL_MS: u64 = 500;
pub const MAX_INTERVAL_MS: u64 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Identity {
    pub pid: u32,
    pub started: u64,
}

#[derive(Clone, Debug)]
pub struct ProcessRow {
    pub identity: Identity,
    pub name: String,
    pub parent: Option<u32>,
    pub resident_bytes: u64,
    pub cpu_percent: f32,
    pub read_bytes: Option<u64>,
    pub written_bytes: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Machine {
    pub os: String,
    pub logical_cpus: usize,
    pub memory_bytes: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sample {
    pub elapsed_ms: u64,
    pub process_count: usize,
    pub cpu_pct: Option<f64>,
    pub resident_bytes: Option<u64>,
    pub read_bps: Option<f64>,
    pub write_bps: Option<f64>,
    #[serde(default)]
    pub counter_value: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Recording {
    pub schema: u32,
    pub title: String,
    pub target: String,
    pub interval_ms: u64,
    pub include_children: bool,
    pub machine: Machine,
    pub captured_at_unix: u64,
    #[serde(default)]
    pub counter_path: Option<String>,
    pub samples: Vec<Sample>,
    pub end_reason: String,
}

pub fn snapshot(system: &mut System) -> Vec<ProcessRow> {
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_cpu().with_memory(),
    );
    let cores = system.cpus().len().max(1) as f32;
    system
        .processes()
        .values()
        .map(|p| {
            let id = Identity {
                pid: p.pid().as_u32(),
                started: p.start_time(),
            };
            ProcessRow {
                identity: id,
                name: p.name().to_string_lossy().into_owned(),
                parent: p.parent().map(Pid::as_u32),
                resident_bytes: p.memory(),
                cpu_percent: p.cpu_usage() / cores,
                read_bytes: None,
                written_bytes: None,
            }
        })
        .collect()
}

pub fn machine(system: &mut System) -> Machine {
    system.refresh_cpu_all();
    system.refresh_memory();
    Machine {
        os: System::long_os_version().unwrap_or_else(|| std::env::consts::OS.into()),
        logical_cpus: system.cpus().len().max(1),
        memory_bytes: system.total_memory(),
    }
}

/// Match root by PID and start time, and descend only through observed living parents.
/// A reparented or already exited process is not counted.
pub fn select_tree(rows: &[ProcessRow], root: Identity, children: bool) -> Vec<&ProcessRow> {
    if root.started == 0 {
        return vec![];
    }
    let Some(root_row) = rows.iter().find(|p| p.identity == root) else {
        return vec![];
    };
    let mut selected = vec![root_row];
    if !children {
        return selected;
    }
    let mut seen = HashSet::from([root.pid]);
    let mut by_parent: HashMap<u32, Vec<&ProcessRow>> = HashMap::new();
    for row in rows {
        if let Some(parent) = row.parent {
            by_parent.entry(parent).or_default().push(row);
        }
    }
    let mut i = 0;
    while i < selected.len() {
        let p = selected[i];
        if let Some(kids) = by_parent.get(&p.identity.pid) {
            for &kid in kids {
                // Avoid children older than their currently observed parent (possible PID reuse).
                if kid.identity.started != 0
                    && kid.identity.started >= p.identity.started
                    && seen.insert(kid.identity.pid)
                {
                    selected.push(kid);
                }
            }
        }
        i += 1;
    }
    selected
}

#[derive(Default)]
pub struct Sampler {
    previous: HashMap<Identity, (Option<u64>, Option<u64>)>,
    last_ms: Option<u64>,
}
impl Sampler {
    pub fn measure(&mut self, selected: &[&ProcessRow], elapsed_ms: u64) -> Sample {
        let time_delta = self
            .last_ms
            .and_then(|ms| elapsed_ms.checked_sub(ms))
            .filter(|d| *d > 0);
        let current: HashMap<_, _> = selected
            .iter()
            .map(|r| (r.identity, (r.read_bytes, r.written_bytes)))
            .collect();
        let consistent = !current.is_empty()
            && current.keys().all(|k| self.previous.contains_key(k))
            && current.len() == self.previous.len();
        let rates = time_delta.filter(|_| consistent).and_then(|d| {
            let mut read = 0_u64;
            let mut write = 0_u64;
            for (id, (r, w)) in &current {
                let (old_r, old_w) = self.previous.get(id)?;
                read = read.checked_add((*r)?.checked_sub((*old_r)?)?)?;
                write = write.checked_add((*w)?.checked_sub((*old_w)?)?)?;
            }
            let seconds = d as f64 / 1000.;
            Some((read as f64 / seconds, write as f64 / seconds))
        });
        let cpu = if !selected.is_empty()
            && consistent
            && time_delta.is_some()
            && selected
                .iter()
                .all(|p| p.cpu_percent.is_finite() && p.cpu_percent >= 0.)
        {
            Some(
                selected
                    .iter()
                    .map(|r| f64::from(r.cpu_percent))
                    .sum::<f64>()
                    .clamp(0., 100.),
            )
        } else {
            None
        };
        let memory = if selected.is_empty() || selected.iter().any(|r| r.resident_bytes == 0) {
            None
        } else {
            selected
                .iter()
                .try_fold(0_u64, |sum, r| sum.checked_add(r.resident_bytes))
        };
        self.previous = current;
        self.last_ms = Some(elapsed_ms);
        Sample {
            elapsed_ms,
            process_count: selected.len(),
            cpu_pct: cpu,
            resident_bytes: memory,
            read_bps: rates.map(|r| r.0),
            write_bps: rates.map(|r| r.1),
            counter_value: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    pub n: usize,
    pub mean: f64,
    pub p95: f64,
    pub max: f64,
}
pub fn stats(values: impl Iterator<Item = Option<f64>>) -> Option<Stats> {
    let mut v: Vec<_> = values.flatten().filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let n = v.len();
    let mean = v.iter().sum::<f64>() / n as f64;
    Some(Stats {
        n,
        mean,
        p95: v[((n as f64 * 0.95).ceil() as usize).saturating_sub(1)],
        max: v[n - 1],
    })
}

pub fn validate(r: &Recording) -> Result<(), String> {
    if r.schema != SCHEMA {
        return Err("Unsupported recording version".into());
    }
    if r.counter_path
        .as_deref()
        .is_some_and(|p| counters::validate_path(p).is_err())
    {
        return Err("Invalid local counter path".into());
    }
    if r.title.trim().is_empty()
        || r.title.len() > 256
        || r.target.len() > 256
        || r.end_reason.len() > 256
        || r.machine.os.len() > 256
        || r.machine.logical_cpus == 0
        || r.machine.logical_cpus > 16384
    {
        return Err("Invalid recording metadata".into());
    }
    if !(MIN_INTERVAL_MS..=MAX_INTERVAL_MS).contains(&r.interval_ms)
        || r.samples.is_empty()
        || r.samples.len() > MAX_SAMPLES
    {
        return Err("Invalid sample count or interval".into());
    }
    let mut last = None;
    for s in &r.samples {
        if s.counter_value
            .is_some_and(|v| !v.is_finite() || r.counter_path.is_none())
        {
            return Err("Invalid custom counter reading".into());
        }
        if last.is_some_and(|v| s.elapsed_ms <= v) || s.elapsed_ms > 86_400_000 {
            return Err("Sample times must increase within 24 hours".into());
        }
        if s.cpu_pct
            .is_some_and(|v| !v.is_finite() || !(0. ..=100.).contains(&v))
            || [s.read_bps, s.write_bps]
                .into_iter()
                .flatten()
                .any(|v| !v.is_finite() || !(0. ..=1e16).contains(&v))
        {
            return Err("Invalid numeric sample".into());
        }
        if s.process_count == 0
            && (s.cpu_pct.is_some()
                || s.resident_bytes.is_some()
                || s.read_bps.is_some()
                || s.write_bps.is_some())
        {
            return Err("Metrics present without a live process".into());
        }
        last = Some(s.elapsed_ms);
    }
    Ok(())
}

pub fn import(path: &Path) -> Result<Recording, String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(MAX_IMPORT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_IMPORT {
        return Err("Recording exceeds 12 MiB limit".into());
    }
    let r = serde_json::from_slice(&bytes).map_err(|e| format!("Invalid JSON: {e}"))?;
    validate(&r)?;
    Ok(r)
}

fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut f = OpenOptions::new().write(true).create_new(true).open(path)?;
    if let Err(e) = f.write_all(bytes).and_then(|_| f.sync_all()) {
        drop(f);
        let _ = fs::remove_file(path);
        return Err(e);
    }
    Ok(())
}
pub fn save(path: &Path, r: &Recording) -> Result<(), String> {
    validate(r)?;
    let bytes = serde_json::to_vec_pretty(r).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_IMPORT {
        return Err("Recording exceeds 12 MiB limit".into());
    }
    write_new(path, &bytes).map_err(|e| e.to_string())
}
pub fn csv(path: &Path, r: &Recording) -> Result<(), String> {
    validate(r)?;
    let mut out = String::from("elapsed_ms,process_count,cpu_pct_total,resident_bytes,read_bytes_per_s,write_bytes_per_s,custom_counter_value\n");
    fn value<T: ToString>(x: Option<T>) -> String {
        x.map(|v| v.to_string()).unwrap_or_default()
    }
    for s in &r.samples {
        use std::fmt::Write;
        let _ = writeln!(
            out,
            "{},{},{},{},{},{},{}",
            s.elapsed_ms,
            s.process_count,
            value(s.cpu_pct),
            value(s.resident_bytes),
            value(s.read_bps),
            value(s.write_bps),
            value(s.counter_value)
        );
    }
    write_new(path, out.as_bytes()).map_err(|e| e.to_string())
}

pub fn warnings(a: &Recording, b: &Recording) -> Vec<&'static str> {
    let mut w = vec!["Compare runs only on the same machine and identical workload. These metrics are observations, not causation."];
    if a.machine != b.machine {
        w.push("Machine configuration differs.");
    }
    if a.target != b.target {
        w.push("Process names differ; confirm comparable workloads.");
    }
    if a.counter_path != b.counter_path {
        w.push("Custom Windows counter paths differ; do not compare those values.");
    }
    if a.interval_ms != b.interval_ms {
        w.push("Sampling intervals differ.");
    }
    if a.include_children != b.include_children {
        w.push("Process-tree selection differs.");
    }
    let duration = |r: &Recording| r.samples.last().map_or(0, |s| s.elapsed_ms);
    if duration(a).abs_diff(duration(b)) > a.interval_ms.max(b.interval_ms) {
        w.push("Run durations differ.");
    }
    if a.samples.len() < 10 || b.samples.len() < 10 {
        w.push("Short recordings: percentiles are unstable.");
    }
    if [a, b].iter().any(|r| {
        r.samples
            .iter()
            .skip(1)
            .any(|s| s.cpu_pct.is_none() || s.read_bps.is_none())
    }) {
        w.push("Some CPU/I/O samples are missing; process membership may have changed.");
    }
    w
}
pub mod counters;
pub mod worker;

/// Read current I/O totals only for the selected processes. Permission failures are unknown.
pub fn collect_io(row: &mut ProcessRow) {
    let v = native_io(row.identity);
    row.read_bytes = v.map(|x| x.0);
    row.written_bytes = v.map(|x| x.1);
}
#[cfg(target_os = "linux")]
fn native_io(id: Identity) -> Option<(u64, u64)> {
    // sysinfo identity is seconds-resolution. This file is local and only two numeric fields are retained.
    let body = fs::read_to_string(format!("/proc/{}/io", id.pid)).ok()?;
    let get = |name: &str| {
        body.lines()
            .find_map(|line| line.strip_prefix(name)?.trim().parse::<u64>().ok())
    };
    Some((get("read_bytes:")?, get("write_bytes:")?))
}
#[cfg(windows)]
fn native_io(id: Identity) -> Option<(u64, u64)> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, FILETIME},
        System::Threading::{
            GetProcessIoCounters, GetProcessTimes, OpenProcess, IO_COUNTERS,
            PROCESS_QUERY_LIMITED_INFORMATION,
        },
    };
    // SAFETY: OpenProcess uses read-only query permissions; all out buffers are initialized,
    // the owned handle is closed immediately, and a failed API call returns no reading.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id.pid);
        if h.is_null() {
            return None;
        }
        let mut creation: FILETIME = std::mem::zeroed();
        let mut exit: FILETIME = std::mem::zeroed();
        let mut kernel: FILETIME = std::mem::zeroed();
        let mut user: FILETIME = std::mem::zeroed();
        let mut counters: IO_COUNTERS = std::mem::zeroed();
        let time_ok = GetProcessTimes(h, &mut creation, &mut exit, &mut kernel, &mut user) != 0;
        let ticks = (u64::from(creation.dwHighDateTime) << 32) | u64::from(creation.dwLowDateTime);
        let started = ticks / 10_000_000;
        let ok = time_ok
            && started.checked_sub(11_644_473_600) == Some(id.started)
            && GetProcessIoCounters(h, &mut counters) != 0;
        CloseHandle(h);
        ok.then_some((counters.ReadTransferCount, counters.WriteTransferCount))
    }
}
#[cfg(not(any(windows, target_os = "linux")))]
fn native_io(_: Identity) -> Option<(u64, u64)> {
    None
}
