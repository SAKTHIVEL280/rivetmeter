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

const ACCENT: Color32 = Color32::from_rgb(108, 151, 244);
const BLUE: Color32 = Color32::from_rgb(68, 175, 154);
fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
fn muted(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        rgb(158, 166, 181)
    } else {
        rgb(83, 92, 108)
    }
}
fn surface(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::new()
        .fill(ui.visuals().window_fill)
        .stroke(egui::Stroke::new(
            1_f32,
            ui.visuals().widgets.noninteractive.bg_stroke.color,
        ))
        .corner_radius(10)
        .inner_margin(egui::Margin::same(14))
}
fn page_title(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).size(27.).family(bold_family()));
    ui.label(RichText::new(subtitle).size(13.).color(muted(ui)));
    ui.add_space(9.);
}
fn section_title(ui: &mut egui::Ui, label: &str) {
    ui.label(RichText::new(label).size(15.).family(bold_family()));
}
fn primary_button(ui: &egui::Ui, label: &str) -> egui::Button<'static> {
    let fill = if ui.visuals().dark_mode {
        rgb(109, 151, 244)
    } else {
        rgb(40, 91, 190)
    };
    let text = if ui.visuals().dark_mode {
        rgb(13, 24, 48)
    } else {
        Color32::WHITE
    };
    egui::Button::new(
        RichText::new(label.to_owned())
            .family(bold_family())
            .color(text),
    )
    .fill(fill)
    .stroke(egui::Stroke::NONE)
    .min_size(Vec2::new(126., 36.))
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1120., 740.])
            .with_min_inner_size([900., 640.]),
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
fn bold_family() -> egui::FontFamily {
    egui::FontFamily::Name("Inter Bold".into())
}
fn configure(ctx: &egui::Context, dark: bool) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "Inter".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/Inter-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "Inter Bold".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/Inter-Bold.ttf"
        ))),
    );
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .insert(0, "Inter".into());
    let mut fallback = fonts.families[&egui::FontFamily::Proportional].clone();
    fallback.insert(0, "Inter Bold".into());
    fonts.families.insert(bold_family(), fallback);
    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    let (base, panel, edge, text, neutral, hover, selected) = if dark {
        (
            rgb(19, 21, 27),
            rgb(26, 29, 37),
            rgb(45, 50, 63),
            rgb(230, 234, 244),
            rgb(34, 38, 48),
            rgb(45, 52, 68),
            rgb(45, 65, 105),
        )
    } else {
        (
            rgb(242, 244, 248),
            rgb(255, 255, 255),
            rgb(216, 221, 232),
            rgb(31, 39, 56),
            rgb(236, 239, 245),
            rgb(224, 230, 242),
            rgb(205, 221, 251),
        )
    };
    style.visuals.panel_fill = base;
    style.visuals.window_fill = panel;
    style.visuals.extreme_bg_color = base;
    style.visuals.faint_bg_color = neutral;
    style.visuals.override_text_color = Some(text);
    style.visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1_f32, edge);
    style.visuals.widgets.noninteractive.fg_stroke.color = if dark {
        rgb(114, 123, 141)
    } else {
        rgb(124, 136, 156)
    };
    style.visuals.selection.bg_fill = selected;
    style.visuals.selection.stroke = egui::Stroke::new(
        1_f32,
        if dark {
            rgb(86, 112, 165)
        } else {
            rgb(120, 154, 211)
        },
    );
    for (w, fill) in [
        (&mut style.visuals.widgets.inactive, neutral),
        (&mut style.visuals.widgets.hovered, hover),
        (&mut style.visuals.widgets.active, selected),
        (&mut style.visuals.widgets.open, selected),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = egui::Stroke::new(1_f32, edge);
        w.fg_stroke = egui::Stroke::new(1_f32, text);
        w.corner_radius = egui::CornerRadius::same(7);
        w.expansion = 0.;
    }
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(14.));
    style
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::proportional(14.));
    style
        .text_styles
        .insert(egui::TextStyle::Small, egui::FontId::proportional(12.));
    style
        .text_styles
        .insert(egui::TextStyle::Heading, egui::FontId::proportional(25.));
    style.spacing.item_spacing = Vec2::new(12., 8.);
    style.spacing.button_padding = Vec2::new(12., 7.);
    style.spacing.interact_size.y = 34.;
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
    compare_io: bool,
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
            compare_io: false,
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
        page_title(
            ui,
            "Capture",
            "Record repeatable application benchmarks, then compare the results.",
        );
        ui.horizontal_top(|ui| {
            let left_width = (ui.available_width() * 0.36).clamp(310.,390.);
            ui.allocate_ui_with_layout(Vec2::new(left_width,0.), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(left_width);
        surface(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            section_title(ui, "Recording setup");
            ui.label(RichText::new("Run name").color(muted(ui)).size(12.));
            ui.add_enabled(!v.running, egui::TextEdit::singleline(&mut self.title).char_limit(160).desired_width(ui.available_width()));
            ui.add_enabled_ui(!v.running, |ui| {
                ui.checkbox(&mut self.children, "Include child processes");
                ui.columns(2, |cols| {
                    cols[0].label(RichText::new("Interval").size(12.).color(muted(&cols[0])));
                    egui::ComboBox::from_id_salt("interval").selected_text(format!("{} ms",self.interval)).width(cols[0].available_width()).show_ui(&mut cols[0], |ui| {
                        for n in [500,1000,2000,5000,10000] { ui.selectable_value(&mut self.interval,n,format!("{n} ms")); }
                    });
                    cols[1].label(RichText::new("Duration").size(12.).color(muted(&cols[1])));
                    cols[1].add(egui::DragValue::new(&mut self.duration).range(5..=3600).suffix(" s"));
                });
            });
            ui.horizontal_wrapped(|ui| {
                let valid = self.selected.is_some_and(|id| {
                    v.processes
                        .iter()
                        .any(|p| p.identity == id && id.started != 0)
                }) && !self.title.trim().is_empty()
                    && self.title.len() <= 256;
                if ui
                    .add_enabled(
                        valid && !v.running && !self.pending && self.saved_current,
                        primary_button(ui, "Start recording"),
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
                            !v.running
                                && !r.samples.is_empty()
                                && !self.saved_current
                                && !self.pending,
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
                ui.vertical(|ui| {
                    ui.label("Optional system counter");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.counter_path)
                            .hint_text(r"\Memory\Available MBytes")
                            .char_limit(200)
                            .desired_width(ui.available_width()),
                    );
                });
                ui.small("English local PDH path. No wildcards or remote hosts.");
            });
            if !self.saved_current && !v.running && !self.pending {
                ui.label("Save or discard this run before starting another.");
            }
            if let Some(id) = self.selected {
                if let Some(p) = v.processes.iter().find(|p| p.identity == id) {
                    ui.label(RichText::new(format!("Target: {} · PID {}",p.name,id.pid)).size(12.).color(muted(ui)));
                }
            }
        });
        ui.add_space(8.);
        surface(ui).show(ui, |ui| {
            ui.horizontal(|ui| {
                section_title(ui, "Processes");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Refresh").clicked() { let _ = self.worker.tx.send(Command::Refresh); }
                });
            });
            ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                            .margin(egui::Margin::symmetric(9,6))
                        .hint_text("Filter processes or PID…")
                        .desired_width(ui.available_width()),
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
            ui.horizontal(|ui| {
                ui.label(RichText::new("PROCESS / PID").size(11.).color(muted(ui)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new("WORKING SET").size(11.).color(muted(ui)));
                });
            });
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("processes")
                .max_height(240.)
                .show_rows(ui, 38., rows.len(), |ui, range| {
                    for row in &rows[range] {
                        ui.horizontal(|ui| {
                            let width = (ui.available_width() - 88.).max(130.);
                            let active = self.selected == Some(row.identity);
                            if ui
                                .add_enabled(
                                    !v.running && row.identity.started != 0,
                                    egui::Button::new(format!(
                                        "{}  ·  {}",
                                        row.name, row.identity.pid
                                    ))
                                    .frame(active)
                                    .fill(if active {ui.visuals().selection.bg_fill} else {Color32::TRANSPARENT})
                                    .stroke(egui::Stroke::NONE)
                                    .corner_radius(7)
                                    .min_size(Vec2::new(width, 32.)).truncate(),
                                )
                                .clicked()
                            {
                                self.selected = Some(row.identity);
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(format!(
                                        "{:.1} MiB",
                                        row.resident_bytes as f64 / 1048576.
                                    ));
                                },
                            );
                        });
                    }
                });
        });
            });
            let width = ui.available_width().max(300.);
            ui.allocate_ui_with_layout(Vec2::new(width,0.), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(width);
        ui.add_space(8.);
        if let Some(r) = &v.recording {
            surface(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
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
                        .family(bold_family()),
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
                ui.add_space(4.);
                for (m, id, label) in [(Metric::Cpu,"capture-cpu","CPU utilization"), (Metric::Memory,"capture-mem","Working set memory")] {
                    ui.horizontal(|ui| {
                        section_title(ui,label);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(display(r.samples.last().and_then(|s|m.get(s)),m)).size(23.).family(bold_family()));
                        });
                    });
                    chart(ui,id,r,None,m,134.,ui.available_width());
                    ui.add_space(4.);
                }
                ui.columns(2,|cols| {
                    for (col,m) in cols.iter_mut().zip([Metric::Read,Metric::Write]) {
                        col.label(RichText::new(m.name()).size(12.).color(muted(col)));
                        col.label(RichText::new(display(r.samples.last().and_then(|s|m.get(s)),m)).size(21.).family(bold_family()));
                    }
                });
            });
        } else {
            surface(ui).show(ui, |ui| {
                section_title(ui, "Capture timeline");
                ui.label(RichText::new("Select a process and start recording to see its CPU, memory and I/O.").color(muted(ui)));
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
            });
        });
    }
    fn recordings(&mut self, ui: &mut egui::Ui) {
        page_title(
            ui,
            "Recordings",
            "Review saved benchmarks, import a run, or export measurements to CSV.",
        );
        surface(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            section_title(ui, "Local library");
            ui.label("Recordings folder");
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.location)
                        .margin(egui::Margin::symmetric(9, 6))
                        .desired_width((ui.available_width() - 260.).max(180.)),
                );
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
        });
        ui.add_space(8.);
        surface(ui).show(ui, |ui| {
            section_title(ui, &format!("{} saved runs", self.library.len()));
            ui.separator();
            if self.library.is_empty() {
                ui.label("No saved recordings yet. Record a workload and click Save run.");
            }
            let mut export = None;
            for (i, (path, r)) in self.library.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&r.title).size(16.).family(bold_family()));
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
        });
    }
    fn compare(&mut self, ui: &mut egui::Ui) {
        page_title(
            ui,
            "Compare runs",
            "Inspect the difference between two recordings of the same workload.",
        );
        if self.library.len() < 2 {
            ui.add_space(12.);
            ui.label("Save or import two recordings first.");
            return;
        }
        self.left = self.left.min(self.library.len() - 1);
        self.right = self.right.min(self.library.len() - 1);
        surface(ui).show(ui, |ui| {
            ui.columns(2, |cols| {
                cols[0].vertical(|ui| {
                    ui.label(
                        RichText::new("A  /  BASELINE")
                            .size(11.)
                            .color(ACCENT)
                            .family(bold_family()),
                    );
                    egui::ComboBox::from_id_salt("left")
                        .selected_text(&self.library[self.left].1.title)
                        .show_ui(ui, |ui| {
                            for (i, (_, r)) in self.library.iter().enumerate() {
                                ui.selectable_value(&mut self.left, i, &r.title);
                            }
                        });
                });
                cols[1].vertical(|ui| {
                    ui.label(
                        RichText::new("B  /  CANDIDATE")
                            .size(11.)
                            .color(BLUE)
                            .family(bold_family()),
                    );
                    egui::ComboBox::from_id_salt("right")
                        .selected_text(&self.library[self.right].1.title)
                        .show_ui(ui, |ui| {
                            for (i, (_, r)) in self.library.iter().enumerate() {
                                ui.selectable_value(&mut self.right, i, &r.title);
                            }
                        });
                });
            });
        });
        ui.add_space(8.);
        if self.left == self.right {
            ui.label("Choose two different recordings.");
            return;
        }
        let a = &self.library[self.left].1;
        let b = &self.library[self.right].1;
        for w in warnings(a, b) {
            ui.label(RichText::new(w).size(12.));
        }
        ui.columns(4, |cols| {
            for (col, m) in
                cols.iter_mut()
                    .zip([Metric::Cpu, Metric::Memory, Metric::Read, Metric::Write])
            {
                surface(col).show(col, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(RichText::new(m.name()).size(12.).color(muted(ui)));
                    let sa = m.summary(a);
                    let sb = m.summary(b);
                    let d = match (sa, sb) {
                        (Some(a), Some(b)) if a.mean > 0. => {
                            format!("{:+.1}%", (b.mean / a.mean - 1.) * 100.)
                        }
                        _ => "N/A".into(),
                    };
                    let color = if d.starts_with('-') {
                        if ui.visuals().dark_mode {
                            BLUE
                        } else {
                            rgb(16, 114, 97)
                        }
                    } else if d.starts_with('+') && d != "+0.0%" {
                        rgb(198, 111, 64)
                    } else {
                        muted(ui)
                    };
                    ui.label(
                        RichText::new(d)
                            .size(25.)
                            .color(color)
                            .family(bold_family()),
                    );
                    ui.spacing_mut().item_spacing.y = 3.;
                    ui.label(RichText::new("MEAN  A / B").size(10.).color(muted(ui)));
                    ui.label(
                        RichText::new(format!(
                            "{} / {}",
                            display(sa.map(|s| s.mean), m),
                            display(sb.map(|s| s.mean), m)
                        ))
                        .size(12.),
                    );
                    ui.label(RichText::new("P95  A / B").size(10.).color(muted(ui)));
                    ui.label(
                        RichText::new(format!(
                            "{} / {}",
                            display(sa.map(|s| s.p95), m),
                            display(sb.map(|s| s.p95), m)
                        ))
                        .size(12.),
                    );
                });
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
        ui.horizontal(|ui| {
            section_title(ui, "Timelines");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new("I/O")
                            .corner_radius(7)
                            .selected(self.compare_io),
                    )
                    .clicked()
                {
                    self.compare_io = true;
                }
                if ui
                    .add(
                        egui::Button::new("CPU & memory")
                            .corner_radius(7)
                            .selected(!self.compare_io),
                    )
                    .clicked()
                {
                    self.compare_io = false;
                }
            });
        });
        let pair = if self.compare_io {
            [Metric::Read, Metric::Write]
        } else {
            [Metric::Cpu, Metric::Memory]
        };
        {
            ui.columns(2, |cols| {
                for (col, m) in cols.iter_mut().zip(pair) {
                    surface(col).show(col, |ui| {
                        section_title(ui, m.name());
                        chart(ui, m.name(), a, Some(b), m, 142., ui.available_width());
                    });
                }
            });
            ui.add_space(8.);
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.render(ctx);
    }
}
impl App {
    fn render(&mut self, ctx: &egui::Context) {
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
        egui::TopBottomPanel::top("header")
            .frame(
                egui::Frame::new()
                    .fill(ctx.style().visuals.window_fill)
                    .inner_margin(egui::Margin::symmetric(20, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    // Small waveform logomark, rendered natively instead of an emoji.
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.), egui::Sense::hover());
                    let painter = ui.painter();
                    painter.rect_filled(rect, 10, rgb(52, 85, 157));
                    let pt = |x: f32, y: f32| rect.min + Vec2::new(x, y);
                    painter.add(egui::Shape::line(
                        vec![
                            pt(7., 20.),
                            pt(12., 20.),
                            pt(16., 10.),
                            pt(21., 25.),
                            pt(25., 15.),
                            pt(29., 15.),
                        ],
                        egui::Stroke::new(2.2_f32, Color32::WHITE),
                    ));
                    ui.label(RichText::new("RivetMeter").size(20.).family(bold_family()));
                    ui.add_space(20.);
                    for (page, label) in [
                        (Page::Capture, "Capture"),
                        (Page::Recordings, "Recordings"),
                        (Page::Compare, "Compare"),
                    ] {
                        if ui
                            .add(
                                egui::Button::new(RichText::new(label).size(14.))
                                    .frame(self.page == page)
                                    .fill(if self.page == page {
                                        ui.visuals().selection.bg_fill
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .stroke(egui::Stroke::NONE)
                                    .corner_radius(9)
                                    .min_size(Vec2::new(94., 36.)),
                            )
                            .clicked()
                        {
                            self.page = page;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(if self.dark { "Light" } else { "Dark" })
                            .clicked()
                        {
                            self.dark = !self.dark;
                            configure(ctx, self.dark);
                        }
                        if let Some(m) = &v.machine {
                            ui.label(
                                RichText::new(format!(
                                    "{} threads · {:.0} GB RAM",
                                    m.logical_cpus,
                                    m.memory_bytes as f64 / 1073741824.
                                ))
                                .size(12.)
                                .color(muted(ui)),
                            );
                        }
                    });
                });
            });
        egui::TopBottomPanel::bottom("status")
            .frame(
                egui::Frame::new()
                    .fill(ctx.style().visuals.window_fill)
                    .inner_margin(egui::Margin::symmetric(20, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.small(&v.status);
                    if !self.notice.is_empty() {
                        ui.separator();
                        ui.small(&self.notice);
                    }
                });
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(ctx.style().visuals.panel_fill)
                    .inner_margin(egui::Margin::symmetric(24, 16)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.page {
                        Page::Capture => self.capture(ui, &v),
                        Page::Recordings => self.recordings(ui),
                        Page::Compare => self.compare(ui),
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
    let plot = Plot::new(id)
        .height(height)
        .width(width)
        .allow_drag(false)
        .allow_zoom(false)
        .allow_scroll(false)
        .grid_spacing(egui::Rangef::new(44., 100.))
        .show_background(false)
        .x_axis_label("Seconds");
    let plot = if b.is_some() {
        plot.legend(Legend::default())
    } else {
        plot
    };
    let (a_color, b_color) = if ui.visuals().dark_mode {
        (ACCENT, BLUE)
    } else {
        (rgb(40, 91, 190), rgb(16, 114, 97))
    };
    plot.show(ui, |p| {
        for (r, label, color) in [(Some(a), "A", a_color), (b, "B", b_color)] {
            if let Some(r) = r {
                for group in segments(r) {
                    p.line(
                        Line::new(label, PlotPoints::from(group))
                            .color(color)
                            .width(2.2_f32),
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
                            Vec2::new(width, 640.),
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
