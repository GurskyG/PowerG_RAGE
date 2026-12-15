//! Obelisk UI (modern RAGE): header, one card with the big GAIN knob in the middle (with the
//! sweet-spot scratch and a glow that heats up with the gain), the tuner on the left, the voice
//! readout, signal chain and gate on the right, and the shared cab card below.

use crate::{macro_map, Meters, ObeliskParams, SWEET_SPOT};
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui};
use rage_dsp::cab::CabLoader;
use rage_ui::cab_rack::{self, RackMeters};
use rage_ui::egui::{Align2, Color32, Pos2, Rect, Shape, Stroke, Vec2};
use rage_ui::modern::{self, RingKnob, RAGE};
use rage_ui::theme::{alpha, mix};
use rage_ui::tuner::Tuner;
use rage_ui::{paint, theme};
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub const WIDTH: u32 = 1060;
pub const HEIGHT: u32 = 600;

pub fn create(params: Arc<ObeliskParams>, meters: Arc<Meters>, loader: Arc<CabLoader>) -> Option<Box<dyn Editor>> {
    create_egui_editor(
        params.editor_state.clone(),
        Tuner::new(),
        |ctx, _| theme::install(ctx),
        move |ctx, setter, tuner| {
            cab_rack::sync_ir_path(&params.ir_path, &loader);
            tuner.update(&meters.tap, meters.sample_rate.load(Ordering::Relaxed));
            rage_ui::canvas(ctx, |ui| draw(ui, &params, setter, &meters, &loader, tuner));
            ctx.request_repaint();
        },
    )
}

/// Name of the zone the knob is in.
fn voice(k: f32) -> (&'static str, &'static str) {
    match k {
        k if k < 2.5 => ("CRUNCH", "edge-of-breakup rhythm"),
        k if k < 5.0 => ("HEAVY", "classic high-gain rhythm"),
        k if k < 7.5 => ("SWEET SPOT", "tight modern rhythm"),
        _ => ("LEAD", "saturated, singing sustain"),
    }
}

/// A small tapered slab: the Obelisk emblem.
fn emblem(painter: &egui::Painter, base: Pos2, h: f32, fill: Color32, edge: Color32) {
    let w = h * 0.26;
    let pts = vec![
        base + Vec2::new(-w / 2.0, 0.0),
        base + Vec2::new(-w * 0.32, -h * 0.84),
        base + Vec2::new(0.0, -h),
        base + Vec2::new(w * 0.32, -h * 0.84),
        base + Vec2::new(w / 2.0, 0.0),
    ];
    painter.add(Shape::convex_polygon(pts, fill, Stroke::new(1.0_f32, edge)));
    // Lit edge on one face.
    painter.line_segment(
        [base + Vec2::new(w * 0.32, -h * 0.84), base + Vec2::new(w / 2.0, 0.0)],
        Stroke::new(1.5_f32, edge),
    );
}

fn draw(
    ui: &mut egui::Ui,
    params: &ObeliskParams,
    setter: &ParamSetter,
    meters: &Meters,
    loader: &Arc<CabLoader>,
    tuner: &Tuner,
) {
    let pal = RAGE;
    let painter = ui.painter().clone();
    let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH as f32, HEIGHT as f32));
    modern::background(&painter, full, &pal);
    let knob = params.gain.unmodulated_plain_value();
    let heat = knob / 10.0;

    // Header.
    emblem(&painter, Pos2::new(46.0, 76.0), 46.0, mix(pal.cap, Color32::BLACK, 0.3), pal.accent);
    paint::glow_text(
        &painter,
        Pos2::new(72.0, 52.0),
        Align2::LEFT_CENTER,
        "Obelisk",
        theme::logo(56.0),
        pal.text,
        pal.accent,
        3.0,
    );
    painter.text(
        Pos2::new(282.0, 62.0),
        Align2::LEFT_CENTER,
        "ONE-KNOB HIGH-GAIN AMPLIFIER",
        theme::label(13.0),
        pal.muted,
    );
    let out = meters.output.load(Ordering::Relaxed);
    painter.text(
        Pos2::new(WIDTH as f32 - 58.0, 52.0),
        Align2::RIGHT_CENTER,
        "TURN IT. PLAY.",
        theme::label(12.0),
        alpha(pal.muted, 0.8),
    );
    modern::status_dot(&painter, Pos2::new(WIDTH as f32 - 40.0, 52.0), pal.accent, 0.6 + 0.4 * (out * 2.0).min(1.0));

    // Amp card.
    let card = Rect::from_min_max(Pos2::new(16.0, 96.0), Pos2::new(WIDTH as f32 - 16.0, 424.0));
    modern::card(&painter, card, &pal);
    let label_y = card.top() + 26.0;

    // ---- Left: tuner ----
    modern::section_label(&painter, Pos2::new(card.left() + 26.0, label_y), "TUNER", &pal);
    let tune_rect = Rect::from_min_size(Pos2::new(card.left() + 26.0, card.top() + 50.0), Vec2::new(290.0, 150.0));
    tuner.draw(&painter, tune_rect, &pal);
    let level = meters.input.load(Ordering::Relaxed);
    painter.text(
        Pos2::new(card.left() + 26.0, card.top() + 228.0),
        Align2::LEFT_CENTER,
        "INPUT",
        theme::label(11.0),
        pal.muted,
    );
    modern::meter_h(
        &painter,
        Rect::from_min_size(Pos2::new(card.left() + 76.0, card.top() + 224.0), Vec2::new(240.0, 8.0)),
        rage_dsp::gain_to_db(level),
        &pal,
    );
    painter.text(
        Pos2::new(card.left() + 26.0, card.top() + 258.0),
        Align2::LEFT_TOP,
        "Aim for peaks around the middle\nof the bar with your guitar's\nvolume on full.",
        theme::label(11.5),
        alpha(pal.muted, 0.75),
    );
    modern::divider(
        &painter,
        Pos2::new(card.left() + 340.0, card.top() + 20.0),
        Pos2::new(card.left() + 340.0, card.bottom() - 20.0),
        &pal,
    );

    // ---- Centre: the one knob ----
    let centre = Pos2::new(WIDTH as f32 / 2.0, card.top() + 154.0);
    paint::radial_glow(&painter, centre, Vec2::splat(150.0 + 40.0 * heat), pal.accent, 0.05 + 0.22 * heat * heat);
    paint::radial_glow(&painter, centre, Vec2::splat(95.0), pal.accent2, 0.06 * heat);
    let big = RingKnob::new(&params.gain, setter, &pal)
        .diameter(150.0)
        .knurl(true)
        .ticks(11)
        .mark(SWEET_SPOT / 10.0)
        .label("GAIN");
    let s = big.size();
    rage_ui::place(ui, Pos2::new(centre.x, card.top() + 154.0 + s.y / 2.0 - 150.0 * 0.7), s, big);
    // Scale numbers around the ring.
    let ring_r = 75.0 * 1.18 + 26.0;
    for i in 0..=10 {
        let a = -0.75 * std::f32::consts::PI + 1.5 * std::f32::consts::PI * i as f32 / 10.0;
        let p = centre + Vec2::new(a.sin(), -a.cos()) * ring_r;
        let lit = i as f32 <= knob + 0.01;
        painter.text(
            p,
            Align2::CENTER_CENTER,
            i.to_string(),
            theme::label(12.0),
            if lit { mix(pal.text, pal.accent, 0.3) } else { alpha(pal.muted, 0.6) },
        );
    }
    modern::divider(
        &painter,
        Pos2::new(card.right() - 340.0, card.top() + 20.0),
        Pos2::new(card.right() - 340.0, card.bottom() - 20.0),
        &pal,
    );

    // ---- Right: voice readout, signal chain, gate ----
    let rx = card.right() - 314.0;
    modern::section_label(&painter, Pos2::new(rx, label_y), "VOICE", &pal);
    let (zone, desc) = voice(knob);
    paint::glow_text(
        &painter,
        Pos2::new(rx, card.top() + 66.0),
        Align2::LEFT_CENTER,
        zone,
        theme::label(26.0),
        pal.text,
        pal.accent,
        1.5 + 2.0 * heat,
    );
    painter.text(Pos2::new(rx, card.top() + 92.0), Align2::LEFT_CENTER, desc, theme::label(12.5), pal.muted);
    let (g, scoop, _) = macro_map(knob);
    painter.text(
        Pos2::new(rx, card.top() + 112.0),
        Align2::LEFT_CENTER,
        format!("preamp {:+.0} dB   ·   mids {:+.1} dB", rage_dsp::gain_to_db(g), scoop),
        theme::label(11.5),
        alpha(pal.muted, 0.8),
    );

    let chain = ["BOOST", "4-STAGE PRE", "PUSH-PULL", "TIGHT 4x12"];
    let cy = card.top() + 150.0;
    let step = 72.0;
    for (i, name) in chain.iter().enumerate() {
        let x = rx + 8.0 + step * i as f32;
        if i + 1 < chain.len() {
            painter.line_segment(
                [Pos2::new(x + 6.0, cy), Pos2::new(x + step - 6.0, cy)],
                Stroke::new(1.5_f32, alpha(pal.accent, 0.5)),
            );
        }
        let on = i < 3 || params.cab.value();
        painter.circle_filled(Pos2::new(x, cy), 5.0, if on { pal.accent } else { alpha(pal.muted, 0.3) });
        painter.text(Pos2::new(x, cy + 16.0), Align2::CENTER_CENTER, *name, theme::label(9.5), pal.muted);
    }

    modern::section_label(&painter, Pos2::new(rx, card.top() + 200.0), "GATE", &pal);
    let gk = RingKnob::new(&params.gate, setter, &pal).diameter(46.0);
    let gs = gk.size();
    rage_ui::place(ui, Pos2::new(rx + 60.0, card.top() + 266.0), gs, gk);
    let gate_open = meters.gate.load(Ordering::Relaxed);
    modern::status_dot(&painter, Pos2::new(rx + 140.0, card.top() + 240.0), pal.accent, gate_open);
    painter.text(Pos2::new(rx + 154.0, card.top() + 240.0), Align2::LEFT_CENTER, "OPEN", theme::label(11.0), pal.muted);
    painter.text(
        Pos2::new(rx + 116.0, card.top() + 272.0),
        Align2::LEFT_TOP,
        "Keyed from your clean\ninput, so it never eats\nthe palm mutes.",
        theme::label(11.0),
        alpha(pal.muted, 0.75),
    );

    // Cab.
    let rack = Rect::from_min_max(Pos2::new(16.0, 436.0), Pos2::new(WIDTH as f32 - 16.0, HEIGHT as f32 - 12.0));
    let rm = RackMeters { input: meters.input.load(Ordering::Relaxed), output: out, gate: Some(gate_open) };
    cab_rack::draw(ui, rack, &pal, loader, &params.cab, &params.output, setter, rm);
}
