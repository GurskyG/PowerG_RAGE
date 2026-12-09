//! Ragehead UI: a tolex amp head with a glowing logo over a red-threaded grille, a row of
//! chicken-head knobs, a CRUNCH/RAGE switch and a jewel lamp, plus a rack-style cab unit with an
//! amber IR display, folder browsing and level meters.

use crate::{Meters, RageheadParams};
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui};
use rage_dsp::cab::CabLoader;
use rage_ui::egui::{Align2, Color32, Pos2, Rect, Stroke, Vec2};
use rage_ui::paint;
use rage_ui::theme::{self, alpha, mix};
use rage_ui::widgets::{self, Knob, KnobStyle, ToggleSwitch};
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub const WIDTH: u32 = 1060;
pub const HEIGHT: u32 = 560;

const AMBER: Color32 = Color32::from_rgb(255, 170, 40);

pub fn create(params: Arc<RageheadParams>, meters: Arc<Meters>, loader: Arc<CabLoader>) -> Option<Box<dyn Editor>> {
    create_egui_editor(
        params.editor_state.clone(),
        (),
        |ctx, _| theme::install(ctx),
        move |ctx, setter, _| {
            sync_ir_path(&params, &loader);
            rage_ui::canvas(ctx, |ui| draw(ui, &params, setter, &meters, &loader));
            ctx.request_repaint();
        },
    )
}

/// Save the successfully loaded IR path into the plugin state so the DAW project remembers it.
fn sync_ir_path(params: &RageheadParams, loader: &CabLoader) {
    let st = loader.status();
    if !st.loading && st.error.is_none() && *params.ir_path.read() != st.path {
        *params.ir_path.write() = st.path;
    }
}

fn draw(ui: &mut egui::Ui, params: &RageheadParams, setter: &ParamSetter, meters: &Meters, loader: &Arc<CabLoader>) {
    let painter = ui.painter().clone();
    let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH as f32, HEIGHT as f32));
    paint::gradient_rect(&painter, full, Color32::from_rgb(22, 18, 20), Color32::from_rgb(4, 4, 6));

    // ---------------- Amp head ----------------
    let head = Rect::from_min_max(Pos2::new(16.0, 14.0), Pos2::new(WIDTH as f32 - 16.0, 384.0));
    let face = paint::amp_head(&painter, head, 11);

    // Grille with logo.
    let grille =
        Rect::from_min_max(face.left_top() + Vec2::new(10.0, 10.0), Pos2::new(face.right() - 10.0, face.top() + 150.0));
    paint::grille(&painter, grille, Color32::from_rgb(14, 10, 12), Color32::from_rgb(70, 12, 16));
    painter.rect_stroke(grille, 4.0, Stroke::new(2.0_f32, alpha(Color32::BLACK, 0.8)), egui::StrokeKind::Inside);
    // Red backlight behind the logo.
    paint::radial_glow(&painter.with_clip_rect(grille), grille.center(), Vec2::new(340.0, 95.0), theme::RAGE_RED, 0.6);
    paint::glow_text(
        &painter,
        grille.center() + Vec2::new(0.0, -6.0),
        Align2::CENTER_CENTER,
        "Ragehead",
        theme::logo(92.0),
        Color32::from_rgb(255, 236, 230),
        theme::RAGE_RED,
        12.0,
    );
    painter.text(
        grille.center_bottom() + Vec2::new(0.0, -14.0),
        Align2::CENTER_CENTER,
        "P O W E R G   R A G E    ·    3 - S T A G E   H I G H   G A I N",
        theme::label(12.0),
        alpha(theme::BONE, 0.65),
    );

    // Control strip.
    let strip = Rect::from_min_max(Pos2::new(face.left(), grille.bottom() + 8.0), face.right_bottom());
    painter.line_segment(
        [strip.left_top() + Vec2::new(10.0, 0.0), strip.right_top() - Vec2::new(10.0, 0.0)],
        Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.15)),
    );
    let row_y = strip.center().y + 4.0;
    let knobs: [&FloatParam; 8] = [
        &params.gate,
        &params.gain,
        &params.bass,
        &params.mid,
        &params.treble,
        &params.presence,
        &params.depth,
        &params.master,
    ];
    let x0 = strip.left() + 62.0;
    let dx = 90.0;
    for (i, p) in knobs.into_iter().enumerate() {
        let accent = if i == 1 { theme::RAGE_RED } else { theme::EMBER };
        let k = Knob::new(p, setter).diameter(46.0).style(KnobStyle::ChickenHead).accent(accent);
        rage_ui::place(ui, Pos2::new(x0 + dx * i as f32, row_y), k.size(), k);
    }
    // Group separator between gate and preamp.
    let sep_x = x0 + dx * 0.5;
    painter.line_segment(
        [Pos2::new(sep_x, row_y - 50.0), Pos2::new(sep_x, row_y + 50.0)],
        Stroke::new(1.0_f32, alpha(theme::BONE, 0.2)),
    );

    let sw_x = x0 + dx * 8.0 + 10.0;
    rage_ui::place(
        ui,
        Pos2::new(sw_x, row_y - 4.0),
        Vec2::new(48.0, 86.0),
        ToggleSwitch::new(&params.rage, setter, "RAGE", "CRUNCH"),
    );
    // Pilot lamp glows hotter in RAGE mode.
    let lamp = if params.rage.value() { theme::RAGE_RED } else { theme::EMBER };
    widgets::jewel(&painter, Pos2::new(strip.right() - 40.0, row_y - 14.0), 11.0, lamp);
    painter.text(
        Pos2::new(strip.right() - 40.0, row_y + 22.0),
        Align2::CENTER_CENTER,
        "POWER",
        theme::label(11.0),
        alpha(theme::BONE, 0.7),
    );

    // ---------------- Cab rack unit ----------------
    let rack = Rect::from_min_max(Pos2::new(16.0, 400.0), Pos2::new(WIDTH as f32 - 16.0, HEIGHT as f32 - 12.0));
    paint::shadow(&painter, rack, 6.0, 10.0);
    paint::rounded_gradient(&painter, rack, 6.0, Color32::from_rgb(46, 47, 52), Color32::from_rgb(20, 20, 24));
    paint::brushed(&painter.with_clip_rect(rack), rack, 0.08, 99);
    for x in [rack.left() + 16.0, rack.right() - 16.0] {
        for y in [rack.top() + 22.0, rack.bottom() - 22.0] {
            paint::screw(&painter, Pos2::new(x, y), 5.0, x * 0.1);
        }
    }

    // Amber IR display.
    let lcd = Rect::from_min_max(
        Pos2::new(rack.left() + 40.0, rack.top() + 18.0),
        Pos2::new(rack.left() + 520.0, rack.bottom() - 18.0),
    );
    painter.rect_filled(lcd.expand(3.0), 6.0, Color32::from_rgb(8, 8, 8));
    paint::gradient_rect(&painter, lcd, Color32::from_rgb(26, 16, 6), Color32::from_rgb(12, 8, 4));
    let mut y = lcd.top();
    while y < lcd.bottom() {
        painter.line_segment(
            [Pos2::new(lcd.left(), y), Pos2::new(lcd.right(), y)],
            Stroke::new(1.0_f32, alpha(Color32::BLACK, 0.35)),
        );
        y += 3.0;
    }
    let status = loader.status();
    painter.text(
        lcd.left_top() + Vec2::new(12.0, 10.0),
        Align2::LEFT_TOP,
        "CAB  IMPULSE RESPONSE",
        theme::label(11.0),
        alpha(AMBER, 0.6),
    );
    let mut name = status.name.clone();
    if name.chars().count() > 34 {
        name = name.chars().take(33).collect::<String>() + "…";
    }
    let name_pos = lcd.left_center() + Vec2::new(12.0, 2.0);
    for d in [Vec2::new(-1.0, 0.0), Vec2::new(1.0, 0.0), Vec2::new(0.0, -1.0), Vec2::new(0.0, 1.0)] {
        painter.text(name_pos + d * 1.5, Align2::LEFT_CENTER, &name, theme::label(26.0), alpha(AMBER, 0.12));
    }
    painter.text(name_pos, Align2::LEFT_CENTER, &name, theme::label(26.0), mix(AMBER, Color32::WHITE, 0.25));
    let (line, col) = if status.loading {
        ("LOADING…".to_string(), AMBER)
    } else if let Some(e) = &status.error {
        (e.to_uppercase(), theme::RAGE_RED)
    } else {
        let cab = if params.cab.value() { "CAB ON" } else { "CAB BYPASSED" };
        (format!("{cab}   ·   {:.1} kHz", loader.sample_rate() / 1000.0), alpha(AMBER, 0.7))
    };
    painter.text(lcd.left_bottom() + Vec2::new(12.0, -10.0), Align2::LEFT_BOTTOM, line, theme::label(11.0), col);

    // Browse buttons.
    let bx = lcd.right() + 20.0;
    let by = lcd.top();
    if widgets::plate_button(ui, Rect::from_min_size(Pos2::new(bx, by), Vec2::new(40.0, 30.0)), "◀").clicked() {
        loader.step(-1);
    }
    if widgets::plate_button(ui, Rect::from_min_size(Pos2::new(bx + 46.0, by), Vec2::new(40.0, 30.0)), "▶").clicked()
    {
        loader.step(1);
    }
    if widgets::plate_button(ui, Rect::from_min_size(Pos2::new(bx, by + 38.0), Vec2::new(86.0, 30.0)), "LOAD IR")
        .clicked()
    {
        pick_ir(loader.clone());
    }
    if widgets::plate_button(ui, Rect::from_min_size(Pos2::new(bx, by + 76.0), Vec2::new(86.0, 26.0)), "BUILT-IN")
        .clicked()
    {
        loader.load(Default::default());
    }

    let cab_x = bx + 140.0;
    rage_ui::place(
        ui,
        Pos2::new(cab_x, rack.center().y),
        Vec2::new(48.0, 86.0),
        ToggleSwitch::new(&params.cab, setter, "CAB", "OFF"),
    );

    let k = Knob::new(&params.output, setter).diameter(44.0).style(KnobStyle::Pedal).accent(AMBER);
    rage_ui::place(ui, Pos2::new(cab_x + 100.0, rack.center().y + 2.0), k.size(), k);

    // Meters and gate LED.
    let mx = rack.right() - 150.0;
    let db = |v: f32| rage_dsp::gain_to_db(v);
    widgets::meter(
        &painter,
        Rect::from_min_size(Pos2::new(mx, rack.top() + 18.0), Vec2::new(16.0, 96.0)),
        db(meters.input.load(Ordering::Relaxed)),
    );
    widgets::meter(
        &painter,
        Rect::from_min_size(Pos2::new(mx + 26.0, rack.top() + 18.0), Vec2::new(16.0, 96.0)),
        db(meters.output.load(Ordering::Relaxed)),
    );
    painter.text(
        Pos2::new(mx + 8.0, rack.bottom() - 12.0),
        Align2::CENTER_CENTER,
        "IN",
        theme::label(10.0),
        alpha(theme::BONE, 0.7),
    );
    painter.text(
        Pos2::new(mx + 34.0, rack.bottom() - 12.0),
        Align2::CENTER_CENTER,
        "OUT",
        theme::label(10.0),
        alpha(theme::BONE, 0.7),
    );
    let gate_open = meters.gate.load(Ordering::Relaxed);
    widgets::led(&painter, Pos2::new(mx + 86.0, rack.center().y - 10.0), 6.0, theme::TOXIC, gate_open);
    painter.text(
        Pos2::new(mx + 86.0, rack.center().y + 16.0),
        Align2::CENTER_CENTER,
        "GATE",
        theme::label(10.0),
        alpha(theme::BONE, 0.7),
    );
}

/// Open a file picker for a WAV IR. The pick runs on its own thread where the OS allows it, so the
/// UI keeps animating; macOS requires dialogs on the main thread.
fn pick_ir(loader: Arc<CabLoader>) {
    let start_dir = std::path::PathBuf::from(loader.status().path).parent().map(|p| p.to_path_buf());
    let pick = move || {
        let mut dialog =
            rfd::FileDialog::new().add_filter("Impulse response (WAV)", &["wav", "WAV"]).set_title("Load cab IR");
        if let Some(dir) = &start_dir {
            dialog = dialog.set_directory(dir);
        }
        if let Some(path) = dialog.pick_file() {
            loader.load(path);
        }
    };
    if cfg!(target_os = "macos") {
        pick();
    } else {
        std::thread::spawn(pick);
    }
}
