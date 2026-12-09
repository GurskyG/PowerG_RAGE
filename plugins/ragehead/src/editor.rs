//! Ragehead UI: a tolex amp head with a glowing logo over a red-threaded grille, a row of
//! chicken-head knobs, a CRUNCH/RAGE switch and a jewel lamp, plus a rack-style cab unit with an
//! amber IR display, folder browsing and level meters.

use crate::{Meters, RageheadParams};
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui};
use rage_dsp::cab::CabLoader;
use rage_ui::cab_rack::{self, RackMeters, RackStyle};
use rage_ui::egui::{Align2, Color32, Pos2, Rect, Stroke, Vec2};
use rage_ui::paint;
use rage_ui::theme::{self, alpha};
use rage_ui::widgets::{self, Knob, KnobStyle, ToggleSwitch};
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub const WIDTH: u32 = 1060;
pub const HEIGHT: u32 = 560;

pub fn create(params: Arc<RageheadParams>, meters: Arc<Meters>, loader: Arc<CabLoader>) -> Option<Box<dyn Editor>> {
    create_egui_editor(
        params.editor_state.clone(),
        (),
        |ctx, _| theme::install(ctx),
        move |ctx, setter, _| {
            cab_rack::sync_ir_path(&params.ir_path, &loader);
            rage_ui::canvas(ctx, |ui| draw(ui, &params, setter, &meters, &loader));
            ctx.request_repaint();
        },
    )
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
    let rack_meters = RackMeters {
        input: meters.input.load(Ordering::Relaxed),
        output: meters.output.load(Ordering::Relaxed),
        gate: Some(meters.gate.load(Ordering::Relaxed)),
    };
    cab_rack::draw(ui, rack, &RackStyle::default(), loader, &params.cab, &params.output, setter, rack_meters);
}
