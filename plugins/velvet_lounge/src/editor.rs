//! Velvet Lounge UI (modern): smoky-blue surfaces, cream knob caps, a script logo, sections for
//! input, EQ and power, and the shared cab card.

use crate::{Meters, VelvetLoungeParams};
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui};
use rage_dsp::cab::CabLoader;
use rage_ui::cab_rack::{self, RackMeters};
use rage_ui::egui::{Align2, Color32, Pos2, Rect, Vec2};
use rage_ui::modern::{self, PillSwitch, RingKnob, VELVET};
use rage_ui::{paint, theme};
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub const WIDTH: u32 = 1060;
pub const HEIGHT: u32 = 560;

pub fn create(params: Arc<VelvetLoungeParams>, meters: Arc<Meters>, loader: Arc<CabLoader>) -> Option<Box<dyn Editor>> {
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

fn draw(
    ui: &mut egui::Ui,
    params: &VelvetLoungeParams,
    setter: &ParamSetter,
    meters: &Meters,
    loader: &Arc<CabLoader>,
) {
    let pal = VELVET;
    let painter = ui.painter().clone();
    let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH as f32, HEIGHT as f32));
    modern::background(&painter, full, &pal);

    // Header.
    paint::glow_text(
        &painter,
        Pos2::new(36.0, 50.0),
        Align2::LEFT_CENTER,
        "Velvet Lounge",
        theme::script(44.0),
        pal.text,
        Color32::from_rgb(90, 140, 210),
        2.5,
    );
    painter.text(
        Pos2::new(352.0, 60.0),
        Align2::LEFT_CENTER,
        "WARM CLEAN TUBE AMPLIFIER",
        theme::label(13.0),
        pal.muted,
    );
    let out = meters.output.load(Ordering::Relaxed);
    modern::status_dot(&painter, Pos2::new(WIDTH as f32 - 40.0, 52.0), pal.accent2, 0.6 + 0.4 * (out * 2.0).min(1.0));

    // Amp card.
    let card = Rect::from_min_max(Pos2::new(16.0, 96.0), Pos2::new(WIDTH as f32 - 16.0, 384.0));
    modern::card(&painter, card, &pal);
    let row = card.center().y + 6.0;
    let label_y = card.top() + 26.0;
    let knob = |p, d| RingKnob::new(p, setter, &pal).diameter(d);
    let place = |ui: &mut egui::Ui, x: f32, k: RingKnob<FloatParam>| {
        let s = k.size();
        rage_ui::place(ui, Pos2::new(x, row), s, k);
    };
    let div = |x: f32| {
        modern::divider(
            &painter,
            Pos2::new(card.left() + x, card.top() + 20.0),
            Pos2::new(card.left() + x, card.bottom() - 20.0),
            &pal,
        )
    };

    modern::section_label(&painter, Pos2::new(card.left() + 26.0, label_y), "INPUT", &pal);
    place(ui, card.left() + 110.0, knob(&params.volume, 68.0));
    let sw = PillSwitch::new(&params.bright, setter, "NORMAL", "BRIGHT", &pal).width(150.0);
    rage_ui::place(ui, Pos2::new(card.left() + 110.0, card.bottom() - 34.0), sw.size(), sw);
    div(220.0);

    modern::section_label(&painter, Pos2::new(card.left() + 240.0, label_y), "EQ", &pal);
    for (i, p) in [&params.bass, &params.mid, &params.treble].into_iter().enumerate() {
        place(ui, card.left() + 330.0 + 120.0 * i as f32, knob(p, 56.0).bipolar(true));
    }
    div(650.0);

    modern::section_label(&painter, Pos2::new(card.left() + 670.0, label_y), "POWER", &pal);
    for (i, p) in [&params.warmth, &params.master].into_iter().enumerate() {
        place(ui, card.left() + 770.0 + 130.0 * i as f32, knob(p, 56.0));
    }

    let rack = Rect::from_min_max(Pos2::new(16.0, 396.0), Pos2::new(WIDTH as f32 - 16.0, HEIGHT as f32 - 12.0));
    let rm = RackMeters { input: meters.input.load(Ordering::Relaxed), output: out, gate: None };
    cab_rack::draw(ui, rack, &pal, loader, &params.cab, &params.output, setter, rm);
}
