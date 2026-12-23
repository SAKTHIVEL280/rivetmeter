#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use eframe::egui::{self, Color32, RichText, Vec2};
use rivetmeter::worker::{Command, View, Worker};
use rivetmeter::{csv, import, save, stats, warnings, Identity, Recording, Sample, Stats};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

#[cfg(debug_assertions)]
mod review;

fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
fn secondary(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        rgb(169, 170, 166)
    } else {
        rgb(81, 83, 79)
    }
}
fn accent(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        rgb(231, 174, 77)
    } else {
        rgb(142, 88, 14)
    }
}
fn baseline(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        rgb(142, 148, 147)
    } else {
        rgb(102, 107, 107)
    }
}
fn number(value: impl Into<String>, size: f32) -> RichText {
    RichText::new(value).monospace().size(size)
}
fn section(ui: &mut egui::Ui, label: &str) {
    ui.label(RichText::new(label).size(17.));
}
fn hairline(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.), egui::Sense::hover());
    ui.painter().line_segment(
        [r.left_center(), r.right_center()],
        egui::Stroke::new(1_f32, ui.visuals().widgets.noninteractive.bg_stroke.color),
    );
}
fn row_button(ui: &egui::Ui, text: &str, active: bool, width: f32) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_owned()).size(14.))
        .fill(if active {
            ui.visuals().selection.bg_fill
        } else {
            Color32::TRANSPARENT
        })
        .stroke(if active {
            egui::Stroke::new(1_f32, ui.visuals().selection.stroke.color)
        } else {
            egui::Stroke::NONE
        })
        .corner_radius(8)
        .min_size(Vec2::new(width, 32.))
        .truncate()
}
fn list_row(
    ui: &mut egui::Ui,
    text: &str,
    active: bool,
    width: f32,
    height: f32,
    enabled: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(width, height),
        if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, enabled, active, text)
    });
    let fill = if active {
        ui.visuals().selection.bg_fill
    } else if response.hovered() && enabled {
        ui.visuals().widgets.hovered.bg_fill
    } else {
        Color32::TRANSPARENT
    };
    let stroke = if response.has_focus() {
        egui::Stroke::new(1_f32, accent(ui))
    } else if active {
        ui.visuals().selection.stroke
    } else {
        egui::Stroke::NONE
    };
    ui.painter()
        .rect(rect, 8, fill, stroke, egui::StrokeKind::Inside);
    let painter = ui.painter_at(rect.shrink2(Vec2::new(8., 0.)));
    let color = if enabled {
        ui.visuals().text_color()
    } else {
        secondary(ui)
    };
    let galley = painter.layout_no_wrap(text.to_owned(), egui::FontId::proportional(14.), color);
    let fits = galley.size().x <= width - 16.;
    painter.galley(
        egui::pos2(rect.left() + 8., rect.center().y - galley.size().y / 2.),
        galley,
        color,
    );
    if !fits {
        response.on_hover_text(text)
    } else {
        response
    }
}
fn primary(ui: &egui::Ui, text: &str, width: f32) -> egui::Button<'static> {
    let (fill, ink) = if ui.visuals().dark_mode {
        (rgb(237, 236, 230), rgb(30, 31, 30))
    } else {
        (rgb(35, 36, 34), Color32::WHITE)
    };
    egui::Button::new(RichText::new(text.to_owned()).color(ink))
        .fill(fill)
        .stroke(egui::Stroke::NONE)
        .corner_radius(8)
        .min_size(Vec2::new(width, 36.))
}
fn status_dot(ui: &mut egui::Ui, text: &str, live: bool) {
    let c = if live { accent(ui) } else { secondary(ui) };
    ui.label(RichText::new(text).size(13.).color(c));
    let (r, _) = ui.allocate_exact_size(Vec2::splat(12.), egui::Sense::hover());
    ui.painter().circle_filled(r.center(), 3.5, c);
}
fn legend_line(ui: &mut egui::Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(20., 12.), egui::Sense::hover());
    ui.painter().line_segment(
        [r.left_center(), r.right_center()],
        egui::Stroke::new(2_f32, color),
    );
}
fn configure(ctx: &egui::Context, dark: bool) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, bytes, family) in [
        (
            "Plex Sans",
            include_bytes!("../assets/fonts/PlexSans-Regular.ttf").as_slice(),
            egui::FontFamily::Proportional,
        ),
        (
            "DM Mono",
            include_bytes!("../assets/fonts/DMMono-Regular.ttf").as_slice(),
            egui::FontFamily::Monospace,
        ),
    ] {
        fonts.font_data.insert(
            name.into(),
            std::sync::Arc::new(egui::FontData::from_static(bytes)),
        );
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, name.into());
    }
    ctx.set_fonts(fonts);
    let mut style = (*ctx.style()).clone();
    style.visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    let (base, panel, edge, text, input, hover, selection, select_edge) = if dark {
        (
            rgb(20, 21, 20),
            rgb(25, 26, 25),
            rgb(49, 50, 48),
            rgb(237, 237, 232),
            rgb(32, 33, 31),
            rgb(42, 43, 41),
            rgb(40, 41, 38),
            rgb(72, 74, 67),
        )
    } else {
        (
            rgb(246, 246, 243),
            rgb(252, 252, 249),
            rgb(218, 219, 214),
            rgb(31, 33, 30),
            rgb(237, 238, 234),
            rgb(228, 230, 225),
            rgb(228, 230, 225),
            rgb(171, 174, 164),
        )
    };
    style.visuals.panel_fill = base;
    style.visuals.window_fill = panel;
    style.visuals.extreme_bg_color = input;
    style.visuals.faint_bg_color = input;
    style.visuals.override_text_color = Some(text);
    style.visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1_f32, edge);
    style.visuals.widgets.noninteractive.fg_stroke =
        egui::Stroke::new(1_f32, secondary_color(dark));
    style.visuals.selection.bg_fill = selection;
    style.visuals.selection.stroke = egui::Stroke::new(1_f32, select_edge);
    for (w, fill) in [
        (&mut style.visuals.widgets.inactive, input),
        (&mut style.visuals.widgets.hovered, hover),
        (&mut style.visuals.widgets.active, selection),
        (&mut style.visuals.widgets.open, selection),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = egui::Stroke::new(1_f32, edge);
        w.fg_stroke = egui::Stroke::new(1_f32, text);
        w.corner_radius = egui::CornerRadius::same(8);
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
        .insert(egui::TextStyle::Heading, egui::FontId::proportional(24.));
    style.spacing.item_spacing = Vec2::new(8., 4.);
    style.spacing.button_padding = Vec2::new(12., 6.);
    style.spacing.interact_size.y = 32.;
    ctx.set_style(style);
}
fn secondary_color(dark: bool) -> Color32 {
    if dark {
        rgb(169, 170, 166)
    } else {
        rgb(81, 83, 79)
    }
}

fn available_metrics(counter: bool) -> Vec<Metric> {
    let mut m = vec![Metric::Cpu, Metric::Memory, Metric::Read, Metric::Write];
    if counter {
        m.push(Metric::Counter);
    }
    m
}
fn metric_tabs(ui: &mut egui::Ui, metric: &mut Metric, metrics: &[Metric]) {
    ui.horizontal_wrapped(|ui| {
        for &m in metrics {
            if ui
                .add(row_button(
                    ui,
                    m.short(),
                    *metric == m,
                    if m == Metric::Counter { 92. } else { 76. },
                ))
                .clicked()
            {
                *metric = m;
            }
        }
    });
    hairline(ui);
}
fn delta(a: Option<Stats>, b: Option<Stats>) -> String {
    match (a, b) {
        (Some(a), Some(b)) if a.mean > 0. => format!("{:+.1}%", (b.mean / a.mean - 1.) * 100.),
        _ => "N/A".into(),
    }
}

fn measurement_table(
    ui: &mut egui::Ui,
    a: &Recording,
    b: Option<&Recording>,
    metrics: &[Metric],
    selected: &mut Metric,
) {
    let w = ui.available_width();
    let count = if b.is_some() { 6 } else { 4 };
    let metric_w = if b.is_some() {
        (w * 0.21).clamp(140., 210.)
    } else {
        (w * 0.28).clamp(116., 160.)
    };
    let other = ((w - metric_w - (count as f32 - 1.) * 8.) / (count as f32 - 1.)).max(58.);
    let labels: Vec<&str> = if b.is_some() {
        vec![
            "Metric",
            "Baseline mean",
            "Candidate mean",
            "Difference",
            "Baseline p95",
            "Candidate p95",
        ]
    } else {
        vec!["Metric", "Last", "Mean", "p95"]
    };
    ui.horizontal(|ui| {
        for (i, &label) in labels.iter().enumerate() {
            let width = if i == 0 { metric_w } else { other };
            table_cell(ui, label, width, 24., false, i != 0, secondary(ui));
        }
    });
    hairline(ui);
    let spacing = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 2.;
    for &m in metrics {
        let sa = m.summary(a);
        ui.horizontal(|ui| {
            if list_row(ui, m.table_name(), m == *selected, metric_w, 28., true).clicked() {
                *selected = m;
            }
            let values = if let Some(b) = b {
                let sb = m.summary(b);
                vec![
                    display(sa.map(|s| s.mean), m),
                    display(sb.map(|s| s.mean), m),
                    delta(sa, sb),
                    display(sa.map(|s| s.p95), m),
                    display(sb.map(|s| s.p95), m),
                ]
            } else {
                vec![
                    display(a.samples.last().and_then(|s| m.get(s)), m),
                    display(sa.map(|s| s.mean), m),
                    display(sa.map(|s| s.p95), m),
                ]
            };
            for value in values {
                let color = if m == *selected {
                    accent(ui)
                } else {
                    ui.visuals().text_color()
                };
                table_cell(ui, &value, other, 28., true, true, color);
            }
        });
        hairline(ui);
    }
    ui.spacing_mut().item_spacing.y = spacing;
}

fn table_cell(
    ui: &mut egui::Ui,
    text: &str,
    width: f32,
    height: f32,
    mono: bool,
    right: bool,
    color: Color32,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::hover());
    let p = ui.painter_at(rect);
    let align = if right {
        egui::Align2::RIGHT_CENTER
    } else {
        egui::Align2::LEFT_CENTER
    };
    let pos = if right {
        rect.right_center() - Vec2::new(4., 0.)
    } else {
        rect.left_center() + Vec2::new(8., 0.)
    };
    p.text(
        pos,
        align,
        text,
        if mono {
            egui::FontId::monospace(12.)
        } else {
            egui::FontId::proportional(12.)
        },
        color,
    );
}
fn empty_trace(ui: &mut egui::Ui, height: f32) {
    let (r, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), height),
        egui::Sense::hover(),
    );
    let p = ui.painter_at(r);
    let color = ui.visuals().widgets.noninteractive.bg_stroke.color;
    for n in 1..5 {
        let y = r.top() + r.height() * n as f32 / 5.;
        p.line_segment(
            [egui::pos2(r.left() + 48., y), egui::pos2(r.right() - 8., y)],
            egui::Stroke::new(1_f32, color),
        );
    }
    p.text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        "No samples yet",
        egui::FontId::proportional(16.),
        secondary(ui),
    );
}
fn nice_step(span: f64) -> f64 {
    if !span.is_finite() || span <= 0. {
        return 1.;
    }
    let raw = (span / 4.).max(1e-12);
    let power = 10f64.powf(raw.log10().floor());
    let ratio = raw / power;
    (if ratio <= 1. {
        1.
    } else if ratio <= 2. {
        2.
    } else if ratio <= 5. {
        5.
    } else {
        10.
    }) * power
}
fn tick(v: f64, step: f64) -> String {
    if v.abs() >= 1_000_000. || (step < 0.001 && v != 0.) {
        return format!("{v:.1e}");
    }
    if step >= 1. {
        format!("{v:.0}")
    } else if step >= 0.1 {
        format!("{v:.1}")
    } else if step >= 0.01 {
        format!("{v:.2}")
    } else {
        format!("{v:.3}")
    }
}
fn trace(ui: &mut egui::Ui, a: &Recording, b: Option<&Recording>, m: Metric, height: f32) {
    let recs = [Some(a), b];
    let observations = recs
        .iter()
        .flatten()
        .flat_map(|r| r.samples.iter().filter_map(|s| m.get(s)))
        .filter(|v| v.is_finite())
        .collect::<Vec<_>>();
    if observations.is_empty() {
        empty_trace(ui, height);
        return;
    }
    let max = observations
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    let min = observations.iter().copied().fold(f64::INFINITY, f64::min);
    let ylow = if matches!(m, Metric::Memory | Metric::Counter) {
        min - (max - min).max(max.abs() * 0.015).max(0.001) * 0.12
    } else {
        0.
    };
    let span = (max - ylow).max(max.abs() * 0.02).max(0.001);
    let step = nice_step(span);
    let lo = (ylow / step).floor() * step;
    let hi = ((max / step).ceil() * step).max(lo + step);
    if !lo.is_finite() || !hi.is_finite() || hi <= lo {
        empty_trace(ui, height);
        return;
    }
    let end = recs
        .iter()
        .flatten()
        .filter_map(|r| r.samples.last().map(|s| s.elapsed_ms as f64 / 1000.))
        .fold(1., f64::max);
    let time_step = nice_step(end);
    let end = (end / time_step).ceil() * time_step;
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), height),
        egui::Sense::hover(),
    );
    let plot = egui::Rect::from_min_max(
        rect.min + Vec2::new(64., 16.),
        rect.max - Vec2::new(28., 32.),
    );
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 12, ui.visuals().window_fill);
    let grid = ui.visuals().widgets.noninteractive.bg_stroke.color;
    let text = secondary(ui);
    let mono = egui::FontId::monospace(11.);
    let to_screen = |t: f64, v: f64| {
        egui::pos2(
            egui::lerp(plot.left()..=plot.right(), (t / end) as f32),
            egui::lerp(plot.bottom()..=plot.top(), ((v - lo) / (hi - lo)) as f32),
        )
    };
    let ticks = (((hi - lo) / step).round() as usize).min(12);
    for k in 0..=ticks {
        let v = lo + k as f64 * step;
        let y = to_screen(0., v).y;
        p.line_segment(
            [egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)],
            egui::Stroke::new(1_f32, grid),
        );
        p.text(
            egui::pos2(plot.left() - 10., y),
            egui::Align2::RIGHT_CENTER,
            tick(v, step),
            mono.clone(),
            text,
        );
    }
    for k in 0..=((end / time_step).round() as usize).min(12) {
        let t = k as f64 * time_step;
        let x = to_screen(t, lo).x;
        p.line_segment(
            [
                egui::pos2(x, plot.bottom()),
                egui::pos2(x, plot.bottom() + 5.),
            ],
            egui::Stroke::new(1_f32, text),
        );
        p.text(
            egui::pos2(x, plot.bottom() + 10.),
            egui::Align2::CENTER_TOP,
            format!("{}s", tick(t, time_step)),
            mono.clone(),
            text,
        );
    }
    let painter = p.with_clip_rect(plot);
    for (rec, color) in [
        (
            Some(a),
            if b.is_some() {
                baseline(ui)
            } else {
                accent(ui)
            },
        ),
        (b, accent(ui)),
    ] {
        if let Some(r) = rec {
            let mut segment = Vec::new();
            for s in &r.samples {
                if let Some(value) = m.get(s).filter(|v| v.is_finite()) {
                    segment.push(to_screen(s.elapsed_ms as f64 / 1000., value));
                } else if !segment.is_empty() {
                    draw_segment(&painter, std::mem::take(&mut segment), color);
                }
            }
            draw_segment(&painter, segment, color);
        }
    }
    let active = b.unwrap_or(a);
    if let Some(s) = active.samples.last() {
        if let Some(v) = m.get(s).filter(|v| v.is_finite()) {
            p.circle_filled(to_screen(s.elapsed_ms as f64 / 1000., v), 3.5, accent(ui));
        }
    }
    if let Some(pos) = response.hover_pos().filter(|pos| plot.contains(*pos)) {
        let t = ((pos.x - plot.left()) / plot.width()) as f64 * end;
        p.line_segment(
            [
                egui::pos2(pos.x, plot.top()),
                egui::pos2(pos.x, plot.bottom()),
            ],
            egui::Stroke::new(1_f32, text),
        );
        let describe = |r: &Recording| {
            r.samples
                .iter()
                .min_by(|a, b| {
                    ((a.elapsed_ms as f64 / 1000. - t).abs())
                        .total_cmp(&((b.elapsed_ms as f64 / 1000. - t).abs()))
                })
                .map(|s| {
                    format!(
                        "{:.1} s  {}",
                        s.elapsed_ms as f64 / 1000.,
                        display(m.get(s), m)
                    )
                })
                .unwrap_or_else(|| "No sample".into())
        };
        let detail = if let Some(b) = b {
            format!("Baseline: {}\nCandidate: {}", describe(a), describe(b))
        } else {
            describe(a)
        };
        response.on_hover_text(detail);
    }
}
fn draw_segment(p: &egui::Painter, points: Vec<egui::Pos2>, color: Color32) {
    if points.len() > 1 {
        p.add(egui::Shape::line(points, egui::Stroke::new(2_f32, color)));
    } else if let Some(pt) = points.first() {
        p.circle_filled(*pt, 2., color);
    }
}

#[cfg(windows)]
fn windows_graphics_options() -> eframe::egui_wgpu::WgpuConfiguration {
    use eframe::egui_wgpu::WgpuSetupCreateNew;
    let mut setup = WgpuSetupCreateNew::default();
    // Prefer the integrated GPU to reduce overhead and avoid waking the
    // discrete GPU just to display a performance recording.
    setup.instance_descriptor.backends = wgpu::Backends::DX12;
    setup.power_preference = wgpu::PowerPreference::LowPower;
    eframe::egui_wgpu::WgpuConfiguration {
        wgpu_setup: setup.into(),
        ..Default::default()
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1240., 820.])
            .with_min_inner_size([980., 480.]),
        #[cfg(not(windows))]
        renderer: eframe::Renderer::Glow,
        #[cfg(windows)]
        renderer: eframe::Renderer::Wgpu,
        #[cfg(windows)]
        wgpu_options: windows_graphics_options(),
        ..Default::default()
    };
    let result = eframe::run_native(
        "RivetMeter",
        options,
        Box::new(|cc| {
            #[cfg(windows)]
            if let (Some(state), Some(path)) = (
                &cc.wgpu_render_state,
                std::env::var_os("RIVETMETER_STARTUP_LOG"),
            ) {
                let info = state.adapter.get_info();
                if let Err(error) = std::fs::write(
                    path,
                    format!(
                        "Graphics adapter: {} ({:?}, {:?})\n",
                        info.name, info.backend, info.device_type
                    ),
                ) {
                    eprintln!("Could not write graphics diagnostic: {error}");
                }
            }
            configure(&cc.egui_ctx, true);
            Ok(Box::new(App::new()))
        }),
    );
    // Opt-in diagnostic for the Windows GUI subsystem, which has no console.
    if let (Err(error), Some(path)) = (&result, std::env::var_os("RIVETMETER_STARTUP_LOG")) {
        std::fs::write(path, format!("{error:?}\n")).unwrap_or_else(|write_error| {
            eprintln!("Could not write startup diagnostic: {write_error}");
        });
    }
    // Give normal Windows desktop users a readable error instead of silently
    // exiting. CI uses the opt-in diagnostic file and never waits for a dialog.
    #[cfg(windows)]
    if let (Err(error), None) = (&result, std::env::var_os("RIVETMETER_STARTUP_LOG")) {
        rfd::MessageDialog::new()
                .set_title("RivetMeter could not start")
                .set_level(rfd::MessageLevel::Error)
                .set_description(format!("Check that your graphics driver supports Direct3D 12. If this persists, report the error below.\n\n{error}"))
                .show();
    }
    result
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
    metric: Metric,
    library_selection: usize,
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
            metric: Metric::Cpu,
            library_selection: 0,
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
        ui.horizontal(|ui| {
            ui.label(RichText::new("Capture").size(32.));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                status_dot(
                    ui,
                    if v.running {
                        "Recording"
                    } else if self.pending {
                        "Starting"
                    } else if v.recording.is_some() {
                        "Capture complete"
                    } else {
                        "Idle"
                    },
                    v.running,
                );
            });
        });
        ui.label(
            RichText::new("Record a workload to measure its resource use").color(secondary(ui)),
        );
        ui.add_space(16.);
        ui.horizontal_top(|ui| {
            let left_width = 284.;
            ui.allocate_ui_with_layout(Vec2::new(left_width,560.), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(left_width);
                section(ui,"Target");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("Find process or PID").desired_width(184.).margin(egui::Margin::symmetric(8,6)));
                    if ui.button("Refresh").clicked() { let _=self.worker.tx.send(Command::Refresh); }
                });
                let q=self.query.to_lowercase();
                let mut rows=v.processes.iter().filter(|p|p.name.to_lowercase().contains(&q)||p.identity.pid.to_string().contains(&q)).collect::<Vec<_>>();
                rows.sort_by(|a,b|b.resident_bytes.cmp(&a.resident_bytes).then(a.identity.pid.cmp(&b.identity.pid)));
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Process").size(12.).color(secondary(ui)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {ui.label(RichText::new("Memory").size(12.).color(secondary(ui)));});
                });
                hairline(ui);
                if rows.is_empty() {ui.label(RichText::new("No matching processes").color(secondary(ui)));}
                egui::ScrollArea::vertical().id_salt("process-list").min_scrolled_height(140.).max_height(168.).auto_shrink([false,false]).show_rows(ui,36.,rows.len(), |ui, range| {
                    for p in &rows[range] {
                        let active=self.selected==Some(p.identity);
                        ui.horizontal(|ui| {
                            let name=format!("{}  ·  {}",p.name,p.identity.pid);
                            if list_row(ui,&name,active,184.,32.,!v.running&&!self.pending&&p.identity.started!=0).clicked(){self.selected=Some(p.identity);}
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                                ui.label(number(format!("{:.1}", p.resident_bytes as f64/1048576.),12.).color(secondary(ui)));
                            });
                        });
                    }
                });
                ui.label(RichText::new("Working set in MiB").size(12.).color(secondary(ui)));
                ui.add_space(16.);
                hairline(ui);
                ui.add_space(4.);
                section(ui,"Recording settings");
                ui.add_enabled_ui(!v.running&&!self.pending,|ui|{
                    ui.label(RichText::new("Run name").size(12.).color(secondary(ui)));
                    ui.add(egui::TextEdit::singleline(&mut self.title).desired_width(ui.available_width()).char_limit(160).margin(egui::Margin::symmetric(8,6)));
                    ui.columns(2, |cols| {
                        cols[0].label(RichText::new("Sample interval").size(12.).color(secondary(&cols[0])));
                        egui::ComboBox::from_id_salt("interval").selected_text(format!("{} ms",self.interval)).width(cols[0].available_width()).show_ui(&mut cols[0],|ui|{
                            for n in [500,1000,2000,5000,10000] {ui.selectable_value(&mut self.interval,n,format!("{n} ms"));}
                        });
                        cols[1].label(RichText::new("Duration").size(12.).color(secondary(&cols[1])));
                        cols[1].add(egui::DragValue::new(&mut self.duration).range(5..=3600).suffix(" s"));
                    });
                    ui.checkbox(&mut self.children,"Include child processes");
                    #[cfg(windows)]
                    egui::CollapsingHeader::new("System counter (optional)").show(ui,|ui|{
                        ui.add(egui::TextEdit::singleline(&mut self.counter_path).hint_text(r"\Memory\Available MBytes").desired_width(ui.available_width()).char_limit(200));
                        ui.small("English local PDH path only");
                    });
                });
                ui.add_space(8.);
                let valid=self.selected.is_some_and(|id|v.processes.iter().any(|p|p.identity==id&&id.started!=0))&&!self.title.trim().is_empty()&&self.title.len()<=256;
                if v.running {
                    if ui.add(primary(ui,"Stop recording",ui.available_width())).clicked(){let _=self.worker.tx.send(Command::Stop);}
                } else if !self.saved_current&&!self.pending {
                    if let Some(r)=&v.recording {
                        if ui.add_enabled(!r.samples.is_empty(),primary(ui,"Save recording",ui.available_width())).clicked(){self.persist(r);}
                    }
                    if ui.button("Discard recording…").clicked(){self.confirm_discard=true;}
                } else if ui.add_enabled(valid&&!self.pending,primary(ui,if self.pending {"Starting…"} else {"Start recording"},ui.available_width())).clicked(){
                    if let Some(root)=self.selected {
                        let _=self.worker.tx.send(Command::Start{root,title:self.title.clone(),children:self.children,interval_ms:self.interval,duration_ms:self.duration*1000,counter_path:if self.counter_path.trim().is_empty(){None}else{Some(self.counter_path.trim().into())}});
                        self.pending=true;self.saved_current=false;self.notice.clear();
                    }
                }
            });
            ui.add_space(8.);
            ui.separator();
            ui.add_space(8.);
            let w=ui.available_width().max(420.);
            ui.allocate_ui_with_layout(Vec2::new(w,560.),egui::Layout::top_down(egui::Align::Min),|ui|{
                ui.set_width(w);
                if let Some(r)=&v.recording {
                    let count=r.samples.len();
                    let elapsed=r.samples.last().map_or(0,|s|s.elapsed_ms);
                    let metrics=available_metrics(r.counter_path.is_some());
                    if !metrics.contains(&self.metric){self.metric=Metric::Cpu;}
                    ui.horizontal(|ui|{
                        ui.vertical(|ui|{
                            ui.label(RichText::new(&r.title).size(20.));
                            ui.label(RichText::new(format!("{}  /  {} samples",r.target,count)).size(13.).color(secondary(ui)));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                            ui.label(number(format!("{:.1} s",elapsed as f64/1000.),24.));
                        });
                    });
                    if v.running {ui.add(egui::ProgressBar::new((elapsed as f32/(self.duration as f32*1000.)).min(1.)).desired_height(3.).fill(accent(ui)));}
                    ui.add_space(12.);
                    metric_tabs(ui,&mut self.metric,&metrics);
                    ui.add_space(8.);
                    let m=self.metric;
                    ui.horizontal(|ui|{
                        ui.label(number(display(r.samples.last().and_then(|s|m.get(s)),m),32.).color(accent(ui)));
                        ui.label(RichText::new(m.name()).size(14.).color(secondary(ui)));
                    });
                    if m==Metric::Counter { if let Some(path)=&r.counter_path { ui.label(RichText::new(path).size(12.).color(secondary(ui))); } }
                    trace(ui,r,None,m,216.);
                    ui.add_space(12.);
                    section(ui,"Measurements");
                    measurement_table(ui,r,None,&metrics,&mut self.metric);
                } else {
                    ui.add_space(16.);
                    ui.label(RichText::new("Ready to record").size(24.));
                    ui.label(RichText::new("Choose a running process, set the interval and duration, then start recording").color(secondary(ui)));
                    empty_trace(ui,244.);
                    ui.label(RichText::new("CPU, memory and I/O readings appear here as samples arrive").color(secondary(ui)));
                }
            });
        });
    }

    fn recordings(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Recordings").size(32.));
                ui.label(RichText::new("Saved benchmark runs").color(secondary(ui)));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Reload folder").clicked() {
                    self.reload_library();
                }
                #[cfg(windows)]
                if ui.add(primary(ui, "Import JSON", 120.)).clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("RivetMeter recording", &["json"])
                        .pick_file()
                    {
                        match import(&path) {
                            Ok(r) => {
                                self.add(r, path.to_string_lossy().into_owned());
                                self.library_selection = self.right;
                            }
                            Err(e) => self.notice = e,
                        }
                    }
                }
            });
        });
        ui.add_space(12.);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Folder").size(12.).color(secondary(ui)));
            ui.add(
                egui::TextEdit::singleline(&mut self.location)
                    .desired_width(ui.available_width())
                    .margin(egui::Margin::symmetric(8, 6)),
            );
        });
        ui.add_space(16.);
        if self.library.is_empty() {
            section(ui, "No saved recordings");
            ui.label(
                RichText::new("Record a workload and save it here to compare or export it later")
                    .color(secondary(ui)),
            );
            if ui.add(primary(ui, "Go to capture", 144.)).clicked() {
                self.page = Page::Capture;
            }
            return;
        }
        self.library_selection = self.library_selection.min(self.library.len() - 1);
        ui.horizontal_top(|ui| {
            let width = 312.;
            ui.allocate_ui_with_layout(
                Vec2::new(width, 500.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(width);
                    section(ui, &format!("{} saved runs", self.library.len()));
                    hairline(ui);
                    egui::ScrollArea::vertical()
                        .id_salt("recording-list")
                        .min_scrolled_height(180.)
                        .max_height(420.)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for (i, (_, r)) in self.library.iter().enumerate() {
                                let sel = self.library_selection == i;
                                if list_row(ui, &r.title, sel, ui.available_width(), 32., true)
                                    .clicked()
                                {
                                    self.library_selection = i;
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "{}  ·  {:.1} s  ·  {} samples",
                                        r.target,
                                        r.samples.last().map_or(0, |s| s.elapsed_ms) as f64 / 1000.,
                                        r.samples.len()
                                    ))
                                    .size(12.)
                                    .color(secondary(ui)),
                                );
                                hairline(ui);
                            }
                        });
                },
            );
            ui.add_space(8.);
            ui.separator();
            ui.add_space(8.);
            let w = ui.available_width().max(400.);
            ui.allocate_ui_with_layout(
                Vec2::new(w, 500.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(w);
                    let (path, r) = &self.library[self.library_selection];
                    ui.label(RichText::new(&r.title).size(24.));
                    ui.label(
                        RichText::new(format!(
                            "{}  /  {} ms interval  /  {} samples",
                            r.target,
                            r.interval_ms,
                            r.samples.len()
                        ))
                        .size(13.)
                        .color(secondary(ui)),
                    );
                    ui.add_space(8.);
                    let metrics = available_metrics(r.counter_path.is_some());
                    if !metrics.contains(&self.metric) {
                        self.metric = Metric::Cpu;
                    }
                    metric_tabs(ui, &mut self.metric, &metrics);
                    if self.metric == Metric::Counter {
                        if let Some(path) = &r.counter_path {
                            ui.label(RichText::new(path).size(12.).color(secondary(ui)));
                        }
                    }
                    trace(ui, r, None, self.metric, 192.);
                    measurement_table(ui, r, None, &metrics, &mut self.metric);
                    ui.add_space(12.);
                    ui.horizontal_wrapped(|ui| {
                        if ui.add(primary(ui, "Compare as candidate", 168.)).clicked() {
                            self.right = self.library_selection;
                            self.page = Page::Compare;
                        }
                        if ui.button("Use as baseline").clicked() {
                            self.left = self.library_selection;
                            self.page = Page::Compare;
                        }
                        if ui.button("Export CSV").clicked() {
                            let mut out = PathBuf::from(path).with_extension("csv");
                            if out.exists() {
                                out = out.with_extension("export.csv");
                            }
                            match csv(&out, r) {
                                Ok(()) => self.notice = format!("Exported: {}", out.display()),
                                Err(e) => self.notice = e,
                            }
                        }
                    });
                },
            );
        });
    }

    fn compare(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Compare runs").size(32.));
        ui.label(
            RichText::new("Compare recordings from the same machine and workload")
                .color(secondary(ui)),
        );
        ui.add_space(16.);
        if self.library.len() < 2 {
            section(ui, "Two recordings required");
            ui.label(
                RichText::new("Save or import two runs to compare their resource use")
                    .color(secondary(ui)),
            );
            if ui.add(primary(ui, "Open recordings", 144.)).clicked() {
                self.page = Page::Recordings;
            }
            return;
        }
        self.left = self.left.min(self.library.len() - 1);
        self.right = self.right.min(self.library.len() - 1);
        ui.columns(2, |cols| {
            cols[0].label(
                RichText::new("Baseline")
                    .color(secondary(&cols[0]))
                    .size(12.),
            );
            egui::ComboBox::from_id_salt("left")
                .selected_text(&self.library[self.left].1.title)
                .width(cols[0].available_width())
                .show_ui(&mut cols[0], |ui| {
                    for (i, (_, r)) in self.library.iter().enumerate() {
                        ui.selectable_value(&mut self.left, i, &r.title);
                    }
                });
            cols[1].label(RichText::new("Candidate").color(accent(&cols[1])).size(12.));
            egui::ComboBox::from_id_salt("right")
                .selected_text(&self.library[self.right].1.title)
                .width(cols[1].available_width())
                .show_ui(&mut cols[1], |ui| {
                    for (i, (_, r)) in self.library.iter().enumerate() {
                        ui.selectable_value(&mut self.right, i, &r.title);
                    }
                });
        });
        if self.left == self.right {
            ui.label("Choose two different recordings");
            return;
        }
        let a = &self.library[self.left].1;
        let b = &self.library[self.right].1;
        for warning in warnings(a, b) {
            ui.label(RichText::new(warning).size(12.).color(secondary(ui)));
        }
        ui.add_space(8.);
        let metrics =
            available_metrics(a.counter_path.is_some() && a.counter_path == b.counter_path);
        if !metrics.contains(&self.metric) {
            self.metric = Metric::Cpu;
        }
        metric_tabs(ui, &mut self.metric, &metrics);
        let m = self.metric;
        let sa = m.summary(a);
        let sb = m.summary(b);
        ui.horizontal(|ui| {
            ui.label(number(display(sb.map(|s| s.mean), m), 32.).color(accent(ui)));
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Candidate mean")
                        .size(12.)
                        .color(secondary(ui)),
                );
                ui.label(RichText::new(format!("{} vs baseline", delta(sa, sb))).size(13.));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new("Candidate").size(12.).color(accent(ui)));
                legend_line(ui, accent(ui));
                ui.label(RichText::new("Baseline").size(12.).color(secondary(ui)));
                legend_line(ui, baseline(ui));
            });
        });
        if m == Metric::Counter {
            if let Some(path) = &a.counter_path {
                ui.label(RichText::new(path).size(12.).color(secondary(ui)));
            }
        }
        trace(ui, a, Some(b), m, 216.);
        ui.add_space(8.);
        section(ui, "Measurement ledger");
        measurement_table(ui, a, Some(b), &metrics, &mut self.metric);
        ui.label(
            RichText::new("Observed resource use, not proof of faster execution")
                .size(12.)
                .color(secondary(ui)),
        );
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
                    .inner_margin(egui::Margin::symmetric(24, 12)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(24.), egui::Sense::hover());
                    let painter = ui.painter();
                    let color = ui.visuals().text_color();
                    painter.line_segment(
                        [
                            r.left_top() + Vec2::new(3., 4.),
                            r.left_bottom() + Vec2::new(3., -4.),
                        ],
                        egui::Stroke::new(2_f32, color),
                    );
                    painter.add(egui::Shape::line(
                        vec![
                            r.left_top() + Vec2::new(8., 4.),
                            r.left_top() + Vec2::new(18., 4.),
                            r.left_top() + Vec2::new(20., 9.),
                            r.left_top() + Vec2::new(8., 13.),
                            r.left_top() + Vec2::new(20., 20.),
                        ],
                        egui::Stroke::new(2_f32, color),
                    ));
                    ui.label(RichText::new("RivetMeter").size(20.));
                    ui.add_space(24.);
                    for (page, label) in [
                        (Page::Capture, "Capture"),
                        (Page::Recordings, "Recordings"),
                        (Page::Compare, "Compare"),
                    ] {
                        let selected = self.page == page;
                        let res = ui.add(row_button(ui, label, selected, 96.));
                        if res.clicked() {
                            self.page = page;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(if self.dark {
                                "Light theme"
                            } else {
                                "Dark theme"
                            })
                            .clicked()
                        {
                            self.dark = !self.dark;
                            configure(ctx, self.dark);
                        }
                        if let Some(m) = &v.machine {
                            ui.label(
                                number(
                                    format!(
                                        "{} threads / {:.0} GiB",
                                        m.logical_cpus,
                                        m.memory_bytes as f64 / 1073741824.
                                    ),
                                    12.,
                                )
                                .color(secondary(ui)),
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
#[derive(Clone, Copy, PartialEq, Eq)]
enum Metric {
    Cpu,
    Memory,
    Read,
    Write,
    Counter,
}
impl Metric {
    fn short(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Memory => "Memory",
            Self::Read => "Read I/O",
            Self::Write => "Write I/O",
            Self::Counter => "Counter",
        }
    }
    fn table_name(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Memory => "Working set",
            Self::Read => "Read I/O",
            Self::Write => "Write I/O",
            Self::Counter => "PDH counter",
        }
    }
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
                Metric::Read | Metric::Write => " MiB/s",
                Metric::Counter => "",
            }
        )
    })
    .unwrap_or_else(|| "N/A".into())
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
    fn chart_scale_is_finite_and_positive_for_empty_small_and_large_spans() {
        for span in [0., 0.00001, 1.0, 17., 100., 1e9, f64::INFINITY] {
            let step = nice_step(span);
            assert!(step.is_finite() && step > 0.);
        }
        assert_eq!(nice_step(40.), 10.);
        assert_ne!(tick(0.0002, 0.0002), tick(0.0004, 0.0002));
    }
    #[test]
    fn trace_renders_missing_samples_without_panicking() {
        let ctx = egui::Context::default();
        configure(&ctx, true);
        let mut r = example("Empty CPU observations");
        for s in &mut r.samples {
            s.cpu_pct = None;
        }
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| trace(ui, &r, None, Metric::Cpu, 216.));
        });
        assert!(!out.shapes.is_empty());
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
            for (width, height) in [(980., 480.), (980., 680.), (1240., 820.)] {
                for page in [Page::Capture, Page::Recordings, Page::Compare] {
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            Vec2::new(width, height),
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
