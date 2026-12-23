use rivetmeter::*;
use std::{
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use sysinfo::System;

fn row(
    pid: u32,
    born: u64,
    parent: Option<u32>,
    cpu: f32,
    mem: u64,
    read: u64,
    write: u64,
) -> ProcessRow {
    ProcessRow {
        identity: Identity { pid, started: born },
        name: format!("test-{pid}"),
        parent,
        resident_bytes: mem,
        cpu_percent: cpu,
        read_bytes: Some(read),
        written_bytes: Some(write),
    }
}
fn fixture() -> Recording {
    Recording {
        schema: SCHEMA,
        title: "Sample".into(),
        target: "app".into(),
        interval_ms: 1000,
        include_children: false,
        machine: Machine {
            os: "Test".into(),
            logical_cpus: 8,
            memory_bytes: 16_000_000_000,
        },
        captured_at_unix: 1,
        counter_path: None,
        samples: vec![
            Sample {
                elapsed_ms: 0,
                process_count: 1,
                cpu_pct: None,
                resident_bytes: Some(10),
                read_bps: None,
                write_bps: None,
                counter_value: None,
            },
            Sample {
                elapsed_ms: 1000,
                process_count: 1,
                cpu_pct: Some(2.),
                resident_bytes: Some(20),
                read_bps: Some(1.),
                write_bps: Some(2.),
                counter_value: None,
            },
        ],
        end_reason: "Stopped".into(),
    }
}
fn temp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "rivetmeter-{}-{}-{name}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}
#[test]
fn root_identity_and_tree() {
    let rows = vec![
        row(1, 10, None, 0., 10, 0, 0),
        row(2, 11, Some(1), 0., 10, 0, 0),
        row(3, 12, Some(2), 0., 10, 0, 0),
        row(4, 4, Some(1), 0., 10, 0, 0),
        row(5, 0, Some(1), 0., 10, 0, 0),
    ];
    let root = rows[0].identity;
    assert_eq!(select_tree(&rows, root, false).len(), 1);
    assert_eq!(
        select_tree(&rows, root, true)
            .iter()
            .map(|p| p.identity.pid)
            .collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert!(select_tree(&rows, Identity { pid: 1, started: 9 }, true).is_empty());
}
#[test]
fn sampler_baseline_and_actual_interval() {
    let first = row(1, 1, None, 8., 10, 100, 200);
    let second = row(1, 1, None, 10., 20, 300, 600);
    let mut s = Sampler::default();
    let a = s.measure(&[&first], 0);
    assert_eq!(a.cpu_pct, None);
    assert_eq!(a.read_bps, None);
    assert_eq!(a.resident_bytes, Some(10));
    let b = s.measure(&[&second], 2000);
    assert_eq!(b.cpu_pct, Some(10.));
    assert_eq!(b.read_bps, Some(100.));
    assert_eq!(b.write_bps, Some(200.));
}
#[test]
fn sampler_marks_membership_change_and_counter_reset() {
    let a = row(1, 1, None, 2., 10, 100, 100);
    let b = row(2, 2, Some(1), 3., 20, 10, 10);
    let reset = row(1, 1, None, 2., 10, 10, 10);
    let mut s = Sampler::default();
    s.measure(&[&a], 0);
    let x = s.measure(&[&a, &b], 1000);
    assert_eq!(x.cpu_pct, None);
    assert_eq!(x.read_bps, None);
    assert_eq!(x.resident_bytes, Some(30));
    assert_eq!(s.measure(&[&a], 2000).read_bps, None);
    assert_eq!(s.measure(&[&reset], 3000).read_bps, None);
    assert_eq!(s.measure(&[], 4000).resident_bytes, None);
}
#[test]
fn percentile_ignores_missing() {
    let s = stats(
        (1..=20)
            .map(|n| Some(n as f64))
            .chain([None, Some(f64::NAN)]),
    )
    .unwrap();
    assert_eq!(s.n, 20);
    assert_eq!(s.mean, 10.5);
    assert_eq!(s.p95, 19.);
    assert_eq!(s.max, 20.);
    assert!(stats([None].into_iter()).is_none());
}
#[test]
fn json_csv_and_no_overwrite() {
    let p = temp("capture.json");
    let c = temp("capture.csv");
    let r = fixture();
    save(&p, &r).unwrap();
    let imported = import(&p).unwrap();
    assert_eq!(imported.samples.len(), 2);
    assert!(save(&p, &r).is_err());
    csv(&c, &r).unwrap();
    assert!(csv(&c, &r).is_err());
    assert!(std::fs::read_to_string(&c).unwrap().contains("0,1,,10,,"));
    std::fs::remove_file(p).unwrap();
    std::fs::remove_file(c).unwrap();
}
#[test]
fn validation_rejects_invalid_and_unknown() {
    let mut r = fixture();
    assert!(validate(&r).is_ok());
    r.schema = 20;
    assert!(validate(&r).is_err());
    r.schema = SCHEMA;
    r.samples[1].elapsed_ms = 0;
    assert!(validate(&r).is_err());
    r.samples[1].elapsed_ms = 1000;
    r.samples[1].cpu_pct = Some(101.);
    assert!(validate(&r).is_err());
    r.samples[1].cpu_pct = Some(3.);
    r.samples[1].process_count = 0;
    assert!(validate(&r).is_err());
}
#[test]
fn import_limits_and_malformed() {
    let p = temp("bad.json");
    std::fs::write(&p, b"{").unwrap();
    assert!(import(&p).is_err());
    std::fs::remove_file(&p).unwrap();
    let f = std::fs::File::create(&p).unwrap();
    f.set_len(MAX_IMPORT + 1).unwrap();
    drop(f);
    assert!(import(&p).is_err());
    std::fs::remove_file(&p).unwrap();
}
#[test]
fn comparison_warns_for_mismatched_runs() {
    let a = fixture();
    let mut b = fixture();
    b.interval_ms = 2000;
    b.machine.logical_cpus = 4;
    b.target = "other".into();
    b.include_children = true;
    let w = warnings(&a, &b);
    assert!(w.iter().any(|s| s.contains("Machine")));
    assert!(w.iter().any(|s| s.contains("intervals")));
    assert!(w.iter().any(|s| s.contains("Process-tree")));
}
#[test]
fn watches_real_current_process() {
    let mut system = System::new();
    let _ = machine(&mut system);
    let rows = snapshot(&mut system);
    let id = rows
        .iter()
        .find(|r| r.identity.pid == std::process::id())
        .unwrap()
        .identity;
    let mut sampler = Sampler::default();
    let a = sampler.measure(&select_tree(&rows, id, false), 0);
    assert!(a.resident_bytes.unwrap() > 0);
    std::thread::sleep(Duration::from_millis(600));
    let rows = snapshot(&mut system);
    let b = sampler.measure(&select_tree(&rows, id, false), 600);
    assert_eq!(b.process_count, 1);
    assert!(b.cpu_pct.is_some());
    assert!(b.resident_bytes.unwrap() > 0);
}
#[test]
fn worker_records_stops_and_round_trips() {
    use rivetmeter::worker::{Command, Worker};
    let w = Worker::new();
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    let id = loop {
        if let Some(p) = w
            .view
            .lock()
            .unwrap()
            .processes
            .iter()
            .find(|p| p.identity.pid == std::process::id())
        {
            break p.identity;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "process discovery timed out"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    w.tx.send(Command::Start {
        root: id,
        title: "Integration".into(),
        children: false,
        interval_ms: 500,
        duration_ms: 1500,
        counter_path: None,
    })
    .unwrap();
    let recording = loop {
        let v = w.view.lock().unwrap();
        if !v.running {
            if let Some(r) = &v.recording {
                if r.samples.len() >= 2 {
                    break r.clone();
                }
            }
        }
        drop(v);
        assert!(std::time::Instant::now() < deadline, "worker timed out");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(recording.end_reason, "Scheduled duration reached");
    validate(&recording).unwrap();
    let p = temp("worker.json");
    save(&p, &recording).unwrap();
    assert_eq!(import(&p).unwrap().target, recording.target);
    std::fs::remove_file(p).unwrap();
}

#[test]
fn validates_only_local_counter_paths() {
    assert!(counters::validate_path(r"\Memory\Available MBytes").is_ok());
    assert!(counters::validate_path(r"\\remote\Memory\Available MBytes").is_err());
    assert!(counters::validate_path(r"\Process(*)\% Processor Time").is_err());
}
#[cfg(windows)]
#[test]
fn native_windows_pdh_available_memory() {
    let mut c = counters::Counter::open(r"\Memory\Available MBytes").expect("local memory counter");
    assert!(c.sample().is_some_and(|v| v > 0.));
}
