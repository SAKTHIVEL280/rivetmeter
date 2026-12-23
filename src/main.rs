#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use eframe::egui::{self, Color32, RichText, Vec2};
use egui_plot::{Legend, Line, Plot, PlotPoints};
use rivetmeter::worker::{Command, View, Worker};
use rivetmeter::{csv, import, save, stats, warnings, Identity, Recording, Sample, Stats};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

#[cfg(debug_assertions)]
mod review;

const ACCENT: Color32 = Color32::from_rgb(112, 183, 169);
const BLUE: Color32 = Color32::from_rgb(144, 164, 239);

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1120., 740.])
            .with_min_inner_size([900., 580.]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "RivetMeter",
        options,
        Box::new(|cc| {
            configure(&cc.egui_ctx, true);
            Ok(Box::new(App::new()))
        }),
    )
}
fn configure(ctx: &egui::Context, dark: bool) {
    let mut style = (*ctx.style()).clone();
    style.visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    if dark {
        style.visuals.panel_fill = Color32::from_rgb(24, 27, 30);
        style.visuals.window_fill = Color32::from_rgb(30, 34, 38);
        style.visuals.extreme_bg_color = Color32::from_rgb(17, 20, 22);
        style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(37, 42, 46);
        style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(49, 56, 60);
        style.visuals.selection.bg_fill = Color32::from_rgb(39, 91, 82);
    }
    style.spacing.item_spacing = Vec2::new(10., 8.);
    style.spacing.button_padding = Vec2::new(12., 7.);
    style.spacing.interact_size.y = 32.;
    ctx.set_style(style);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Capture,
    Recordings,
    Compare,
}
struct App {
    worker: Worker,
    selected: Option<Identity>,
    query: String,
    title: String,
    children: bool,
    interval: u64,
    duration: u64,
    page: Page,
    library: Vec<(String, Recording)>,
    left: usize,
    right: usize,
    location: String,
    notice: String,
    dark: bool,
    pending: bool,
    counter_path: String,
    saved_current: bool,
    confirm_discard: bool,
    #[cfg(debug_assertions)]
    review: Option<review::Review>,
}
fn default_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("LOCALAPPDATA") {
        PathBuf::from(p).join("RivetMeter").join("recordings")
    } else if let Some(p) = std::env::var_os("XDG_DATA_HOME") {
        PathBuf::from(p).join("rivetmeter").join("recordings")
    } else if let Some(p) = std::env::var_os("HOME") {
        PathBuf::from(p).join(".local/share/rivetmeter/recordings")
    } else {
        PathBuf::from("recordings")
    }
}
impl App {
    fn new() -> Self {
        let mut app = Self {
            worker: Worker::new(),
            selected: None,
            query: String::new(),
            title: String::from("Benchmark 1"),
            children: true,
            interval: 1000,
            duration: 60,
            page: Page::Capture,
            library: vec![],
            left: 0,
            right: 0,
            location: default_dir().to_string_lossy().into_owned(),
            notice: String::new(),
            dark: true,
            pending: false,
            counter_path: String::new(),
            saved_current: true,
            confirm_discard: false,
            #[cfg(debug_assertions)]
            review: review::Review::from_env(),
        };
        app.reload_library();
        app
    }
    fn reload_library(&mut self) {
        let path = Path::new(&self.location);
        if let Ok(entries) = std::fs::read_dir(path) {
            for e in entries.flatten().take(300) {
                let p = e.path();
                if p.extension().is_some_and(|x| x == "json") {
                    let key = p.to_string_lossy().into_owned();
                    if !self.library.iter().any(|(k, _)| k == &key) {
                        if let Ok(r) = import(&p) {
                            self.library.push((key, r));
                        }
                    }
                }
            }
        }
    }
    fn add(&mut self, r: Recording, path: String) {
        if let Some(i) = self.library.iter().position(|(p, _)| p == &path) {
            self.library[i].1 = r;
            self.right = i;
        } else {
            self.library.push((path, r));
            self.right = self.library.len() - 1;
        }
    }
    fn persist(&mut self, r: &Recording) {
        let path = PathBuf::from(&self.location);
        if let Err(e) = std::fs::create_dir_all(&path) {
            self.notice = e.to_string();
            return;
        }
        let mut file = path.join(format!("capture-{}.json", r.captured_at_unix));
        for n in 1..100 {
            if !file.exists() {
                break;
            }
            file = path.join(format!("capture-{}-{n}.json", r.captured_at_unix));
        }
        match save(&file, r) {
            Ok(()) => {
                self.notice = format!("Saved: {}", file.display());
                self.add(r.clone(), file.to_string_lossy().into_owned());
                self.saved_current = true;
            }
            Err(e) => self.notice = e,
        }
    }
    fn capture(&mut self, ui: &mut egui::Ui, v: &View) {
        ui.heading("Record a workload");
        ui.label("Choose an application, then run the same task for each capture.");
        ui.add_space(8.);
        ui.horizontal(|ui| {
            ui.label("Run name");
            ui.add_enabled(
                !v.running,
                egui::TextEdit::singleline(&mut self.title)
                    .char_limit(160)
                    .desired_width(250.),
            );
            ui.add_enabled_ui(!v.running, |ui| {
                ui.checkbox(&mut self.children, "Include child processes");
            });
        });
        ui.horizontal(|ui| {
            ui.add_enabled_ui(!v.running, |ui| {
                ui.label("Sample every");
                egui::ComboBox::from_id_salt("interval")
                    .selected_text(format!("{} ms", self.interval))
                    .show_ui(ui, |ui| {
                        for n in [500, 1000, 2000, 5000, 10000] {
                            ui.selectable_value(&mut self.interval, n, format!("{n} ms"));
                        }
                    });
                ui.label("Duration");
                ui.add(
                    egui::DragValue::new(&mut self.duration)
                        .range(5..=3600)
                        .suffix(" s"),
                );
            });
            let valid = self.selected.is_some_and(|id| {
                v.processes
                    .iter()
                    .any(|p| p.identity == id && id.started != 0)
            }) && !self.title.trim().is_empty()
                && self.title.len() <= 256;
            if ui
                .add_enabled(
                    valid && !v.running && !self.pending && self.saved_current,
                    egui::Button::new("Start recording").fill(Color32::from_rgb(30, 100, 83)),
                )
                .clicked()
            {
                if let Some(root) = self.selected {
                    let _ = self.worker.tx.send(Command::Start {
                        root,
                        title: self.title.clone(),
                        children: self.children,
                        interval_ms: self.interval,
                        duration_ms: self.duration * 1000,
                        counter_path: if self.counter_path.trim().is_empty() {
                            None
                        } else {
                            Some(self.counter_path.trim().into())
                        },
                    });
                    self.pending = true;
                    self.saved_current = false;
                    self.notice.clear();
                }
            }
            if ui
                .add_enabled(v.running, egui::Button::new("Stop"))
                .clicked()
            {
                let _ = self.worker.tx.send(Command::Stop);
            }
            if let Some(r) = &v.recording {
                if ui
                    .add_enabled(
                        !v.running && !r.samples.is_empty() && !self.saved_current && !self.pending,
                        egui::Button::new("Save run"),
                    )
                    .clicked()
                {
                    self.persist(r);
                }
                if !self.saved_current
                    && !v.running
                    && !self.pending
                    && ui.button("Discard run…").clicked()
                {
                    self.confirm_discard = true;
                }
            }
        });
        #[cfg(windows)]
        ui.add_enabled_ui(!v.running && !self.pending, |ui| {
            ui.horizontal(|ui| {
                ui.label("Optional system counter");
                ui.add(
                    egui::TextEdit::singleline(&mut self.counter_path)
                        .hint_text(r"\Memory\Available MBytes")
                        .char_limit(200)
                        .desired_width(260.),
                );
            });
            ui.small("English local PDH path. No wildcards or remote hosts.");
        });
        if !self.saved_current && !v.running && !self.pending {
            ui.label("Save or discard this run before starting another.");
        }
        if let Some(id) = self.selected {
            if let Some(p) = v.processes.iter().find(|p| p.identity == id) {
                ui.small(format!("Selected: {} (PID {})", p.name, id.pid));
            }
        }
        if let Some(r) = &v.recording {
            let count = r.samples.len();
            let elapsed = r.samples.last().map_or(0, |s| s.elapsed_ms);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(if v.running {
                        "● RECORDING"
                    } else {
                        "CAPTURE ENDED"
                    })
                    .color(ACCENT)
                    .strong(),
                );
                ui.label(format!(
                    "{:.1}s  /  {count} samples",
                    elapsed as f64 / 1000.
                ));
                ui.label(&r.target);
            });
            if v.running {
                ui.add(
                    egui::ProgressBar::new(
                        (elapsed as f32 / (self.duration as f32 * 1000.)).min(1.),
                    )
                    .show_percentage(),
                );
            }
            metric_row(ui, r);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label("CPU · share of total capacity");
                    chart(
                        ui,
                        "capture-cpu",
                        r,
                        None,
                        Metric::Cpu,
                        125.,
                        (ui.available_width() / 2. - 8.).max(260.),
                    );
                });
                ui.vertical(|ui| {
                    ui.label("Memory · working set / RSS");
                    chart(
                        ui,
                        "capture-mem",
                        r,
                        None,
                        Metric::Memory,
                        125.,
                        ui.available_width().max(260.),
                    );
                });
            });
        }
        if let Some(r) = &v.recording {
            if let Some(path) = &r.counter_path {
                ui.label(format!("PDH: {path}"));
                chart(
                    ui,
                    "live-pdh",
                    r,
                    None,
                    Metric::Counter,
                    120.,
                    ui.available_width(),
                );
            }
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Running processes").strong());
            ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Filter processes or PID…")
                    .desired_width(230.),
            );
            if ui.button("Refresh").clicked() {
                let _ = self.worker.tx.send(Command::Refresh);
            }
        });
        ui.label(
            "Selecting a process records only its current identity. No processes are changed.",
        );
        let mut rows = v
            .processes
            .iter()
            .filter(|p| {
                let q = self.query.to_lowercase();
                p.name.to_lowercase().contains(&q) || p.identity.pid.to_string().contains(&q)
            })
            .collect::<Vec<_>>();
        rows.sort_by(|a, b| {
            b.resident_bytes
                .cmp(&a.resident_bytes)
                .then(a.identity.pid.cmp(&b.identity.pid))
        });
        egui::ScrollArea::vertical()
            .id_salt("processes")
            .max_height(240.)
            .show_rows(ui, 30., rows.len(), |ui, range| {
                for row in &rows[range] {
                    ui.horizontal(|ui| {
                        let active = self.selected == Some(row.identity);
                        if ui
                            .add_enabled(
                                !v.running && row.identity.started != 0,
                                egui::Button::new(format!("{}  ·  {}", row.name, row.identity.pid))
                                    .selected(active),
                            )
                            .clicked()
                        {
                            self.selected = Some(row.identity);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(format!("{:.1} MiB", row.resident_bytes as f64 / 1048576.));
                        });
                    });
                }
            });
    }
    fn recordings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Recordings");
        ui.label("Your captures stay as local JSON files. Import previous runs or export CSV for analysis.");
        ui.add_space(8.);
        ui.label("Recordings folder");
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.location);
            if ui.button("Reload folder").clicked() {
                self.reload_library();
            }
        });
        #[cfg(windows)]
        if ui.button("Import JSON…").clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("RivetMeter recording", &["json"])
                .pick_file()
            {
                match import(&path) {
                    Ok(r) => self.add(r, path.to_string_lossy().into_owned()),
                    Err(e) => self.notice = e,
                }
            }
        }
        ui.separator();
        if self.library.is_empty() {
            ui.label("No saved recordings yet. Record a workload and click Save run.");
        }
        let mut export = None;
        for (i, (path, r)) in self.library.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(&r.title).strong());
                    ui.small(format!(
                        "{} · {} samples · {:.1}s",
                        r.target,
                        r.samples.len(),
                        r.samples.last().map_or(0, |s| s.elapsed_ms) as f64 / 1000.
                    ));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Export CSV").clicked() {
                        export = Some((path.clone(), r.clone()));
                    }
                    if ui.button("Use as B").clicked() {
                        self.right = i;
                        self.page = Page::Compare;
                    }
                    if ui.button("Use as A").clicked() {
                        self.left = i;
                        self.page = Page::Compare;
                    }
                });
            });
            ui.separator();
        }
        if let Some((path, r)) = export {
            let mut out = PathBuf::from(path).with_extension("csv");
            if out.exists() {
                out = out.with_extension("export.csv");
            }
            match csv(&out, &r) {
                Ok(()) => self.notice = format!("Exported: {}", out.display()),
                Err(e) => self.notice = e,
            }
        }
    }
    fn compare(&mut self, ui: &mut egui::Ui) {
        ui.heading("Compare two runs");
        ui.label("Use the same machine, workload and sampling settings. Lower observations are not proof of a faster application.");
        if self.library.len() < 2 {
            ui.add_space(12.);
            ui.label("Save or import two recordings first.");
            return;
        }
        self.left = self.left.min(self.library.len() - 1);
        self.right = self.right.min(self.library.len() - 1);
        ui.horizontal(|ui| {
            ui.label(RichText::new("A · Baseline").color(ACCENT).strong());
            egui::ComboBox::from_id_salt("left")
                .selected_text(&self.library[self.left].1.title)
                .show_ui(ui, |ui| {
                    for (i, (_, r)) in self.library.iter().enumerate() {
                        ui.selectable_value(&mut self.left, i, &r.title);
                    }
                });
            ui.label(RichText::new("B · Candidate").color(BLUE).strong());
            egui::ComboBox::from_id_salt("right")
                .selected_text(&self.library[self.right].1.title)
                .show_ui(ui, |ui| {
                    for (i, (_, r)) in self.library.iter().enumerate() {
                        ui.selectable_value(&mut self.right, i, &r.title);
                    }
                });
        });
        if self.left == self.right {
            ui.label("Choose two different recordings.");
            return;
        }
        let a = &self.library[self.left].1;
        let b = &self.library[self.right].1;
        for w in warnings(a, b) {
            ui.label(RichText::new(w).size(12.));
        }
        ui.separator();
        egui::Grid::new("comparison")
            .striped(true)
            .num_columns(5)
            .min_col_width(90.)
            .show(ui, |ui| {
                for h in ["Metric", "A mean", "B mean", "B vs A", "p95 A / B"] {
                    ui.strong(h);
                }
                ui.end_row();
                for m in [Metric::Cpu, Metric::Memory, Metric::Read, Metric::Write] {
                    ui.label(m.name());
                    let sa = m.summary(a);
                    let sb = m.summary(b);
                    ui.label(display(sa.map(|s| s.mean), m));
                    ui.label(display(sb.map(|s| s.mean), m));
                    let d = match (sa, sb) {
                        (Some(a), Some(b)) if a.mean > 0. => {
                            format!("{:+.1}%", (b.mean / a.mean - 1.) * 100.)
                        }
                        _ => "N/A".into(),
                    };
                    ui.label(d);
                    ui.label(format!(
                        "{} / {}",
                        display(sa.map(|s| s.p95), m),
                        display(sb.map(|s| s.p95), m)
                    ));
                    ui.end_row();
                }
            });
        ui.add_space(8.);
        if a.counter_path.is_some() && a.counter_path == b.counter_path {
            ui.label(format!(
                "PDH: {}",
                a.counter_path.as_deref().unwrap_or_default()
            ));
            chart(
                ui,
                "compare-counter",
                a,
                Some(b),
                Metric::Counter,
                130.,
                ui.available_width(),
            );
        }
        for m in [Metric::Cpu, Metric::Memory, Metric::Read, Metric::Write] {
            ui.label(m.name());
            chart(ui, m.name(), a, Some(b), m, 130., ui.available_width());
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let v = self.worker.view.lock().unwrap().clone();
        #[cfg(debug_assertions)]
        let v = if let Some(mut review) = self.review.take() {
            let view = review.prepare(ctx, self);
            self.review = Some(review);
            view
        } else {
            v
        };
        if self.pending && v.running {
            self.pending = false;
        }
        if self.pending
            && (v.status.starts_with("The selected process")
                || v.status.starts_with("Cannot start:"))
        {
            self.pending = false;
            self.saved_current = true;
        }
        if self.pending
            && v.recording
                .as_ref()
                .is_some_and(|r| !r.samples.is_empty() && r.end_reason != "In progress")
            && !v.running
            && v.status.contains("Save or compare")
        {
            self.pending = false;
        }
        if self.confirm_discard {
            egui::Window::new("Discard unsaved capture?").collapsible(false).resizable(false).show(ctx,|ui|{
                ui.label("The current unsaved recording will not be recoverable after starting another run.");
                if ui.button("Keep recording").clicked(){self.confirm_discard=false;}
                if ui.button("Discard recording").clicked(){self.saved_current=true;self.confirm_discard=false;}
            });
        }
        if ctx.input(|i| i.viewport().close_requested())
            && (v.running || !self.saved_current || self.pending)
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.notice = "Stop and save or discard the recording before closing.".into();
        }
        egui::TopBottomPanel::top("header").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(10.);
                ui.label(RichText::new("RIVETMETER").size(18.).strong());
                ui.label(
                    RichText::new("LOCAL PERFORMANCE LAB")
                        .size(10.)
                        .color(ACCENT),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button(if self.dark { "Light mode" } else { "Dark mode" })
                        .clicked()
                    {
                        self.dark = !self.dark;
                        configure(ctx, self.dark);
                    }
                    ui.label("v0.1");
                });
            });
            ui.add_space(4.);
        });
        egui::SidePanel::left("rail")
            .resizable(false)
            .exact_width(164.)
            .show(ctx, |ui| {
                ui.add_space(14.);
                for (p, s) in [
                    (Page::Capture, "Capture"),
                    (Page::Recordings, "Recordings"),
                    (Page::Compare, "Compare"),
                ] {
                    ui.selectable_value(&mut self.page, p, s);
                }
                ui.separator();
                ui.label(RichText::new("LOCAL ONLY").small().color(ACCENT));
                ui.small("No accounts.\nNo telemetry.");
                if let Some(m) = &v.machine {
                    ui.add_space(24.);
                    ui.small(format!(
                        "{} logical CPUs\n{:.1} GiB RAM",
                        m.logical_cpus,
                        m.memory_bytes as f64 / 1073741824.
                    ));
                }
            });
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.small(&v.status);
                if !self.notice.is_empty() {
                    ui.separator();
                    ui.small(&self.notice);
                }
            });
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(10.);
                    match self.page {
                        Page::Capture => self.capture(ui, &v),
                        Page::Recordings => self.recordings(ui),
                        Page::Compare => self.compare(ui),
                    }
                });
        });
        #[cfg(debug_assertions)]
        if let Some(review) = self.review.as_mut() {
            review.after_draw(ctx);
        }
        ctx.request_repaint_after(if v.running || self.pending {
            Duration::from_millis(200)
        } else {
            Duration::from_secs(2)
        });
    }
}
#[derive(Clone, Copy)]
enum Metric {
    Cpu,
    Memory,
    Read,
    Write,
    Counter,
}
impl Metric {
    fn name(self) -> &'static str {
        match self {
            Self::Cpu => "CPU (%)",
            Self::Memory => "Resident memory (MiB)",
            Self::Read => "Read I/O (MiB/s)",
            Self::Write => "Write I/O (MiB/s)",
            Self::Counter => "PDH counter",
        }
    }
    fn get(self, s: &Sample) -> Option<f64> {
        match self {
            Self::Cpu => s.cpu_pct,
            Self::Memory => s.resident_bytes.map(|x| x as f64 / 1048576.),
            Self::Read => s.read_bps.map(|x| x / 1048576.),
            Self::Write => s.write_bps.map(|x| x / 1048576.),
            Self::Counter => s.counter_value,
        }
    }
    fn summary(self, r: &Recording) -> Option<Stats> {
        stats(r.samples.iter().map(|s| self.get(s)))
    }
}
fn display(v: Option<f64>, m: Metric) -> String {
    v.map(|x| {
        format!(
            "{:.2}{}",
            x,
            match m {
                Metric::Cpu => "%",
                Metric::Memory => " MiB",
                _ => " MiB/s",
            }
        )
    })
    .unwrap_or_else(|| "N/A".into())
}
fn metric_row(ui: &mut egui::Ui, r: &Recording) {
    ui.columns(4, |cols| {
        for (col, m) in
            cols.iter_mut()
                .zip([Metric::Cpu, Metric::Memory, Metric::Read, Metric::Write])
        {
            col.small(m.name());
            let value = r.samples.last().and_then(|s| m.get(s));
            col.label(RichText::new(display(value, m)).size(21.).strong());
        }
    });
}
fn chart(
    ui: &mut egui::Ui,
    id: &str,
    a: &Recording,
    b: Option<&Recording>,
    m: Metric,
    height: f32,
    width: f32,
) {
    // Render contiguous segments separately so missing observations never turn into fabricated lines.
    let segments = |r: &Recording| {
        let mut groups = vec![];
        let mut segment = vec![];
        for sample in &r.samples {
            if let Some(v) = m.get(sample) {
                segment.push([sample.elapsed_ms as f64 / 1000., v]);
            } else if !segment.is_empty() {
                groups.push(std::mem::take(&mut segment));
            }
        }
        if !segment.is_empty() {
            groups.push(segment);
        }
        groups
    };
    Plot::new(id)
        .height(height)
        .width(width)
        .allow_drag(false)
        .allow_zoom(false)
        .allow_scroll(false)
        .legend(Legend::default())
        .show(ui, |p| {
            for (r, label, color) in [(Some(a), "A", ACCENT), (b, "B", BLUE)] {
                if let Some(r) = r {
                    for group in segments(r) {
                        p.line(
                            Line::new(label, PlotPoints::from(group))
                                .color(color)
                                .width(1.8_f32),
                        );
                    }
                }
            }
        });
}

#[cfg(test)]
mod ui_tests {
    use super::*;
    use rivetmeter::{Machine, SCHEMA};
    fn example(name: &str) -> Recording {
        Recording {
            schema: SCHEMA,
            title: name.into(),
            target: "example.exe".into(),
            interval_ms: 1000,
            include_children: true,
            machine: Machine {
                os: "Test fixture".into(),
                logical_cpus: 8,
                memory_bytes: 16 * 1024 * 1024 * 1024,
            },
            captured_at_unix: 1,
            counter_path: None,
            end_reason: "Test".into(),
            samples: (0..12)
                .map(|t| Sample {
                    elapsed_ms: t * 1000,
                    process_count: 2,
                    cpu_pct: (t > 0).then_some(3.0 + t as f64),
                    resident_bytes: Some(120 * 1024 * 1024 + t * 2048),
                    read_bps: (t > 0).then_some(1024.),
                    write_bps: (t > 0).then_some(2048.),
                    counter_value: None,
                })
                .collect(),
        }
    }
    #[test]
    fn all_views_render_at_normal_and_minimum_width() {
        let ctx = egui::Context::default();
        configure(&ctx, true);
        let mut app = App::new();
        app.library = vec![
            ("a".into(), example("Baseline")),
            ("b".into(), example("Candidate")),
        ];
        app.right = 1;
        let view = View {
            recording: Some(example("Completed")),
            status: "Test".into(),
            ..Default::default()
        };
        for dark in [true, false] {
            configure(&ctx, dark);
            for width in [900., 1120.] {
                for page in [Page::Capture, Page::Recordings, Page::Compare] {
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            Vec2::new(width - 164., 600.),
                        )),
                        ..Default::default()
                    };
                    let output = ctx.run(input, |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| match page {
                            Page::Capture => app.capture(ui, &view),
                            Page::Recordings => app.recordings(ui),
                            Page::Compare => app.compare(ui),
                        });
                    });
                    assert!(!output.shapes.is_empty());
                }
            }
        }
    }
}
