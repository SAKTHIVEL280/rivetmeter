use crate::{
    machine, select_tree, snapshot, Identity, Machine, ProcessRow, Recording, Sampler, MAX_SAMPLES,
    SCHEMA,
};
use std::{
    sync::{
        mpsc::{self, Receiver, Sender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use sysinfo::System;

#[derive(Clone, Default)]
pub struct View {
    pub processes: Vec<ProcessRow>,
    pub recording: Option<Recording>,
    pub running: bool,
    pub status: String,
    pub machine: Option<Machine>,
}

pub enum Command {
    Start {
        root: Identity,
        title: String,
        children: bool,
        interval_ms: u64,
        duration_ms: u64,
        counter_path: Option<String>,
    },
    Stop,
    Refresh,
    Shutdown,
}

pub struct Worker {
    pub view: Arc<Mutex<View>>,
    pub tx: Sender<Command>,
    join: Option<thread::JoinHandle<()>>,
}
impl Worker {
    pub fn new() -> Self {
        let view = Arc::new(Mutex::new(View::default()));
        let (tx, rx) = mpsc::channel();
        let v = Arc::clone(&view);
        let join = thread::spawn(move || run(v, rx));
        Self {
            view,
            tx,
            join: Some(join),
        }
    }
}
impl Default for Worker {
    fn default() -> Self {
        Self::new()
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Shutdown);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

struct Active {
    root: Identity,
    start: Instant,
    sampler: Sampler,
    duration_ms: u64,
    counter: Option<crate::counters::Counter>,
}
fn run(view: Arc<Mutex<View>>, rx: Receiver<Command>) {
    let mut system = System::new();
    let info = machine(&mut system);
    let mut active: Option<Active> = None;
    let mut next = Instant::now();
    {
        let mut v = view.lock().unwrap();
        v.machine = Some(info.clone());
        v.status = "Choose a process to record.".into();
    }
    loop {
        let wait = next.saturating_duration_since(Instant::now());
        let cmd = rx.recv_timeout(wait);
        match cmd {
            Ok(Command::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
            Ok(Command::Refresh) => {
                next = Instant::now();
                continue;
            }
            Ok(Command::Stop) => {
                if active.take().is_some() {
                    let mut v = view.lock().unwrap();
                    v.running = false;
                    if let Some(r) = v.recording.as_mut() {
                        r.end_reason = "Stopped by user".into();
                    }
                    v.status = "Capture stopped. Save or compare the recording.".into();
                }
                next = Instant::now();
            }
            Ok(Command::Start {
                root,
                title,
                children,
                interval_ms,
                duration_ms,
                counter_path,
            }) => {
                if active.is_some() {
                    continue;
                }
                if !(crate::MIN_INTERVAL_MS..=crate::MAX_INTERVAL_MS).contains(&interval_ms)
                    || !(500..=3_600_000).contains(&duration_ms)
                    || title.trim().is_empty()
                    || title.len() > 256
                    || root.started == 0
                {
                    view.lock().unwrap().status =
                        "Cannot start: invalid recording configuration".into();
                    continue;
                }
                let rows = snapshot(&mut system);
                let Some(r) = rows.iter().find(|r| r.identity == root) else {
                    view.lock().unwrap().status =
                        "The selected process has exited. Choose another.".into();
                    continue;
                };
                let counter = match counter_path
                    .as_deref()
                    .map(crate::counters::Counter::open)
                    .transpose()
                {
                    Ok(c) => c,
                    Err(e) => {
                        view.lock().unwrap().status = format!("Cannot start: {e}");
                        continue;
                    }
                };
                let mut v = view.lock().unwrap();
                v.recording = Some(Recording {
                    schema: SCHEMA,
                    title,
                    target: r.name.clone(),
                    interval_ms,
                    include_children: children,
                    machine: info.clone(),
                    captured_at_unix: SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs(),
                    samples: vec![],
                    counter_path,
                    end_reason: "In progress".into(),
                });
                v.running = true;
                v.status = "Recording locally".into();
                active = Some(Active {
                    root,
                    start: Instant::now(),
                    sampler: Sampler::default(),
                    duration_ms,
                    counter,
                });
                next = Instant::now();
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if Instant::now() < next {
            continue;
        }
        let rows = snapshot(&mut system);
        let mut v = view.lock().unwrap();
        v.processes = rows.clone();
        if let Some(a) = active.as_mut() {
            let r = v.recording.as_mut().expect("active recording");
            let mut selected_rows: Vec<_> = select_tree(&rows, a.root, r.include_children)
                .into_iter()
                .cloned()
                .collect();
            for row in &mut selected_rows {
                crate::collect_io(row);
            }
            let selected: Vec<_> = selected_rows.iter().collect();
            let elapsed = a.start.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
            let interval = r.interval_ms;
            if r.samples.last().is_none_or(|s| elapsed > s.elapsed_ms) {
                let mut sample = a.sampler.measure(&selected, elapsed);
                sample.counter_value = a.counter.as_mut().and_then(|c| c.sample());
                r.samples.push(sample);
            }
            let end = if selected.is_empty() {
                Some("Target exited")
            } else if r.samples.len() >= MAX_SAMPLES {
                Some("Sample limit reached")
            } else if elapsed >= a.duration_ms {
                Some("Scheduled duration reached")
            } else {
                None
            };
            if let Some(reason) = end {
                r.end_reason = reason.into();
                v.running = false;
                v.status = format!("{reason}. Save or compare the recording.");
                active = None;
            }
            next = Instant::now() + Duration::from_millis(interval);
        } else {
            next = Instant::now() + Duration::from_secs(3);
        }
    }
}
