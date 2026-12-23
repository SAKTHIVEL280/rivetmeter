//! Debug-only screenshot fixture. No real process is monitored or saved.
use super::*;
use rivetmeter::{Machine, ProcessRow, SCHEMA};
use std::fs;

pub(super) struct Review {
    directory: PathBuf,
    index: usize,
    frames: usize,
    requested: bool,
}

impl Review {
    pub(super) fn from_env() -> Option<Self> {
        std::env::var_os("RIVETMETER_REVIEW_DIR").map(|path| Self {
            directory: path.into(),
            index: 0,
            frames: 0,
            requested: false,
        })
    }

    pub(super) fn prepare(&mut self, ctx: &egui::Context, app: &mut App) -> View {
        const NAMES: [&str; 4] = ["capture", "recordings", "compare", "compare-light"];
        if let Some(image) = ctx.input(|i| {
            i.events.iter().find_map(|event| match event {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        }) {
            if self.requested && self.index < NAMES.len() {
                fs::create_dir_all(&self.directory).expect("create screenshot directory");
                write_bmp(
                    &self.directory.join(format!("{}.bmp", NAMES[self.index])),
                    &image,
                )
                .expect("write screenshot");
                self.index += 1;
                self.frames = 0;
                self.requested = false;
            }
        }
        if self.index >= NAMES.len() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let baseline = recording("Browser startup · build 1", false);
        let candidate = recording("Browser startup · build 2", true);
        app.library = vec![
            ("baseline.json".into(), baseline.clone()),
            ("candidate.json".into(), candidate.clone()),
        ];
        app.left = 0;
        app.right = 1;
        app.library_selection = 1;
        app.page = match self.index {
            0 => Page::Capture,
            1 => Page::Recordings,
            _ => Page::Compare,
        };
        let dark = self.index < 3;
        if app.dark != dark {
            app.dark = dark;
            configure(ctx, dark);
        }
        app.title = "Browser startup · build 2".into();
        app.location = r"C:\RivetMeter\recordings".into();
        app.notice = "Illustrative sample data".into();
        let processes: Vec<_> = [
            "browser.exe",
            "editor.exe",
            "terminal.exe",
            "rivetmeter.exe",
        ]
        .iter()
        .enumerate()
        .map(|(i, name)| ProcessRow {
            identity: Identity {
                pid: 1240 + i as u32 * 17,
                started: 1,
            },
            name: (*name).into(),
            parent: None,
            resident_bytes: (500 - i as u64 * 105) * 1048576,
            cpu_percent: 2.0,
            read_bytes: None,
            written_bytes: None,
        })
        .collect();
        app.selected = Some(processes[0].identity);
        View {
            processes,
            machine: Some(baseline.machine.clone()),
            recording: Some(candidate),
            running: false,
            status: "Capture complete · 60 samples".into(),
        }
    }

    pub(super) fn after_draw(&mut self, ctx: &egui::Context) {
        if self.index >= 4 {
            return;
        }
        self.frames += 1;
        if self.frames >= 4 && !self.requested {
            self.requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

fn recording(name: &str, candidate: bool) -> Recording {
    Recording {
        schema: SCHEMA,
        title: name.into(),
        target: "browser.exe".into(),
        interval_ms: 1000,
        include_children: true,
        machine: Machine {
            os: "Windows · sample".into(),
            logical_cpus: 8,
            memory_bytes: 16 * 1073741824,
        },
        captured_at_unix: 1797990000,
        counter_path: None,
        end_reason: "Duration reached".into(),
        samples: (0..60)
            .map(|t| {
                let noise = ((t * 17 + 13) % 11) as f64 * 0.19;
                let activity = if t < 12 {
                    26.0 * (-((t as f64 - 5.0) / 4.0).powi(2)).exp()
                } else if (24..34).contains(&t) {
                    15.0 * (-((t as f64 - 28.0) / 2.8).powi(2)).exp()
                } else if (43..51).contains(&t) {
                    10.0 * (-((t as f64 - 46.0) / 2.0).powi(2)).exp()
                } else {
                    0.0
                };
                let cpu = if candidate {
                    2.8 + activity * 0.64 + noise
                } else {
                    4.5 + activity + noise * 1.5
                };
                let memory = if candidate { 394 } else { 520 };
                Sample {
                    elapsed_ms: t * 1000,
                    process_count: 3,
                    cpu_pct: (t > 0).then_some(cpu),
                    resident_bytes: Some((memory + t / 3 + t % 7) * 1048576),
                    read_bps: (t > 0)
                        .then_some((0.04 + activity * 0.018 + noise * 0.02) * 1048576.),
                    write_bps: (t > 0)
                        .then_some((0.02 + activity * 0.002 + noise * 0.01) * 1048576.),
                    counter_value: None,
                }
            })
            .collect(),
    }
}

// BMP avoids adding screenshot-only dependencies to the application.
fn write_bmp(path: &Path, image: &egui::ColorImage) -> std::io::Result<()> {
    use std::io::Write;
    let [w, h] = image.size;
    let bytes = (w * h * 4) as u32;
    let mut file = fs::File::create(path)?;
    file.write_all(b"BM")?;
    for n in [54 + bytes, 0, 54, 40, w as u32, h as u32] {
        file.write_all(&n.to_le_bytes())?;
    }
    file.write_all(&1u16.to_le_bytes())?;
    file.write_all(&32u16.to_le_bytes())?;
    for n in [0, bytes, 2835, 2835, 0, 0] {
        file.write_all(&n.to_le_bytes())?;
    }
    for row in image.pixels.chunks(w).rev() {
        for p in row {
            file.write_all(&[p.b(), p.g(), p.r(), 255])?;
        }
    }
    Ok(())
}
