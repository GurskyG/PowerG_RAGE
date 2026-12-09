//! Smoke Rings UI: smoky-blue enclosure, cream knobs, a script logo over drifting smoke rings,
//! and an LED that blinks in time with the delay.

use crate::SmokeRingsParams;
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui};
use rage_ui::egui::{Align2, Color32, Pos2, Rect, Stroke, Vec2};
use rage_ui::paint;
use rage_ui::theme::{self, alpha};
use rage_ui::widgets::{self, Footswitch, Knob, KnobStyle};
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub const WIDTH: u32 = 360;
pub const HEIGHT: u32 = 580;

pub fn create(params: Arc<SmokeRingsParams>, wet: Arc<AtomicF32>) -> Option<Box<dyn Editor>> {
    create_egui_editor(
        params.editor_state.clone(),
        (),
        |ctx, _| theme::install(ctx),
        move |ctx, setter, _| {
            rage_ui::canvas(ctx, |ui| draw(ui, &params, setter, &wet));
            ctx.request_repaint();
        },
    )
}

fn draw(ui: &mut egui::Ui, params: &SmokeRingsParams, setter: &ParamSetter, wet: &AtomicF32) {
    let painter = ui.painter().clone();
    let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH as f32, HEIGHT as f32));
    paint::gradient_rect(&painter, full, Color32::from_rgb(20, 26, 36), Color32::from_rgb(6, 8, 12));
    let body = full.shrink2(Vec2::new(22.0, 20.0));
    let inner =
        paint::pedal_enclosure(&painter, body, Color32::from_rgb(84, 112, 144), Color32::from_rgb(26, 38, 58), 31);
    let cx = body.center().x;
    let t = ui.input(|i| i.time) as f32;

    // Knobs: TIME REPEATS MIX, then TONE and WOBBLE.
    let knob = |p, d| {
        Knob::new(p, setter).diameter(d).style(KnobStyle::Cream).accent(theme::SOFT_AMBER).label_color(theme::CREAM)
    };
    for (i, p) in [&params.time, &params.repeats, &params.mix].into_iter().enumerate() {
        let k = knob(p, 52.0);
        rage_ui::place(ui, Pos2::new(cx - 100.0 + 100.0 * i as f32, 108.0), k.size(), k);
    }
    for (i, p) in [&params.tone, &params.wobble].into_iter().enumerate() {
        let k = knob(p, 40.0);
        rage_ui::place(ui, Pos2::new(cx - 55.0 + 110.0 * i as f32, 212.0), k.size(), k);
    }

    // Art panel: rings of smoke drifting up behind the logo.
    let art = Rect::from_min_max(Pos2::new(inner.left() + 4.0, 280.0), Pos2::new(inner.right() - 4.0, 400.0));
    paint::rounded_gradient(&painter, art, 10.0, Color32::from_rgb(12, 18, 28), Color32::from_rgb(26, 36, 52));
    let clip = painter.with_clip_rect(art.shrink(2.0));
    for k in 0..5 {
        let phase = (t * 0.08 + k as f32 * 0.2).fract();
        let c = Pos2::new(
            art.left() + 60.0 + 40.0 * k as f32 + 10.0 * (t * 0.5 + k as f32).sin(),
            art.bottom() - phase * art.height(),
        );
        let r = 12.0 + phase * 30.0;
        let a = 0.35 * (1.0 - phase);
        let pts: Vec<Pos2> = (0..48)
            .map(|i| {
                let ang = i as f32 / 48.0 * std::f32::consts::TAU;
                c + Vec2::new(ang.cos() * r * 1.5, ang.sin() * r * 0.55)
            })
            .collect();
        clip.add(egui::Shape::closed_line(pts.clone(), Stroke::new(6.0_f32, alpha(theme::CREAM, a * 0.25))));
        clip.add(egui::Shape::closed_line(pts, Stroke::new(1.5_f32, alpha(theme::CREAM, a))));
    }
    paint::glow_text(
        &painter,
        art.center() + Vec2::new(0.0, -6.0),
        Align2::CENTER_CENTER,
        "Smoke Rings",
        theme::script(42.0),
        theme::CREAM,
        Color32::from_rgb(90, 140, 210),
        3.0,
    );
    painter.text(
        art.center_bottom() + Vec2::new(0.0, -14.0),
        Align2::CENTER_CENTER,
        "A N A L O G   D E L A Y",
        theme::label(12.0),
        alpha(theme::CREAM, 0.75),
    );

    // LED blinks at the delay time and glows with the repeats.
    let engaged = !params.bypass.value();
    let period = (params.time.value() / 1000.0).max(0.03);
    let beat: f32 = if (t % period) < 0.06 { 1.0 } else { 0.0 };
    let lvl = wet.load(Ordering::Relaxed).min(1.0);
    let led = if engaged { (0.45 + 0.55 * beat).max(lvl) } else { 0.0 };
    widgets::led(&painter, Pos2::new(cx, 428.0), 6.5, theme::SOFT_AMBER, led);

    rage_ui::place(ui, Pos2::new(cx, 490.0), Vec2::splat(74.0), Footswitch::new(&params.bypass, setter));
    paint::engraved_text(
        &painter,
        Pos2::new(cx, body.bottom() - 14.0),
        Align2::CENTER_CENTER,
        "PowerG",
        theme::label(11.0),
        alpha(theme::CREAM, 0.6),
    );
}
