//! Ragehead UI (modern): header with the logo and the CRUNCH/RAGE switch, one card with the amp
//! controls grouped by section, and the shared cab card below.

use crate::{Meters, RageheadParams};
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui};
use rage_dsp::cab::CabLoader;
use rage_ui::cab_rack::{self, RackMeters};
use rage_ui::egui::{Align2, Pos2, Rect, Vec2};
use rage_ui::modern::{self, PillSwitch, RingKnob, RAGE};
use rage_ui::{paint, theme};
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
    let pal = RAGE;
    let painter = ui.painter().clone();
    let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH as f32, HEIGHT as f32));
    modern::background(&painter, full, &pal);

    // Header.
    paint::glow_text(
        &painter,
        Pos2::new(36.0, 52.0),
        Align2::LEFT_CENTER,
        "Ragehead",
        theme::logo(56.0),
        pal.text,
        pal.accent,
        3.0,
    );
    painter.text(
        Pos2::new(268.0, 62.0),
        Align2::LEFT_CENTER,
        "3-STAGE HIGH-GAIN AMPLIFIER",
        theme::label(13.0),
        pal.muted,
    );
    let sw = PillSwitch::new(&params.rage, setter, "CRUNCH", "RAGE", &pal).width(170.0);
    rage_ui::place(ui, Pos2::new(WIDTH as f32 - 150.0, 52.0), sw.size(), sw);
    let out = meters.output.load(Ordering::Relaxed);
    modern::status_dot(&painter, Pos2::new(WIDTH as f32 - 40.0, 52.0), pal.accent, 0.6 + 0.4 * (out * 2.0).min(1.0));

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

    modern::section_label(&painter, Pos2::new(card.left() + 26.0, label_y), "GATE", &pal);
    place(ui, card.left() + 82.0, knob(&params.gate, 46.0));
    modern::divider(
        &painter,
        Pos2::new(card.left() + 150.0, card.top() + 20.0),
        Pos2::new(card.left() + 150.0, card.bottom() - 20.0),
        &pal,
    );

    modern::section_label(&painter, Pos2::new(card.left() + 170.0, label_y), "PREAMP", &pal);
    place(ui, card.left() + 240.0, knob(&params.gain, 68.0));
    modern::divider(
        &painter,
        Pos2::new(card.left() + 320.0, card.top() + 20.0),
        Pos2::new(card.left() + 320.0, card.bottom() - 20.0),
        &pal,
    );

    modern::section_label(&painter, Pos2::new(card.left() + 340.0, label_y), "EQ", &pal);
    for (i, p) in [&params.bass, &params.mid, &params.treble].into_iter().enumerate() {
        place(ui, card.left() + 410.0 + 100.0 * i as f32, knob(p, 52.0).bipolar(true));
    }
    modern::divider(
        &painter,
        Pos2::new(card.left() + 680.0, card.top() + 20.0),
        Pos2::new(card.left() + 680.0, card.bottom() - 20.0),
        &pal,
    );

    modern::section_label(&painter, Pos2::new(card.left() + 700.0, label_y), "POWER AMP", &pal);
    for (i, p) in [&params.presence, &params.depth, &params.master].into_iter().enumerate() {
        place(ui, card.left() + 770.0 + 100.0 * i as f32, knob(p, 52.0));
    }

    // Cab.
    let rack = Rect::from_min_max(Pos2::new(16.0, 396.0), Pos2::new(WIDTH as f32 - 16.0, HEIGHT as f32 - 12.0));
    let rm = RackMeters {
        input: meters.input.load(Ordering::Relaxed),
        output: out,
        gate: Some(meters.gate.load(Ordering::Relaxed)),
    };
    cab_rack::draw(ui, rack, &pal, loader, &params.cab, &params.output, setter, rm);
}
