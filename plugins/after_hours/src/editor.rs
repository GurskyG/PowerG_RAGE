//! After Hours UI: smoky-blue enclosure, cream knobs, a night sky with a crescent moon and
//! twinkling stars behind the script logo, and an LED that glows with the tail.

use crate::AfterHoursParams;
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui};
use rage_ui::egui::{Align2, Color32, Pos2, Rect, Vec2};
use rage_ui::paint::{self, Lcg};
use rage_ui::theme::{self, alpha};
use rage_ui::widgets::{self, Footswitch, Knob, KnobStyle};
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub const WIDTH: u32 = 360;
pub const HEIGHT: u32 = 580;

pub fn create(params: Arc<AfterHoursParams>, tail: Arc<AtomicF32>) -> Option<Box<dyn Editor>> {
    create_egui_editor(
        params.editor_state.clone(),
        (),
        |ctx, _| theme::install(ctx),
        move |ctx, setter, _| {
            rage_ui::canvas(ctx, |ui| draw(ui, &params, setter, &tail));
            ctx.request_repaint();
        },
    )
}

fn draw(ui: &mut egui::Ui, params: &AfterHoursParams, setter: &ParamSetter, tail: &AtomicF32) {
    let painter = ui.painter().clone();
    let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH as f32, HEIGHT as f32));
    paint::gradient_rect(&painter, full, Color32::from_rgb(20, 26, 36), Color32::from_rgb(6, 8, 12));
    let body = full.shrink2(Vec2::new(22.0, 20.0));
    let inner =
        paint::pedal_enclosure(&painter, body, Color32::from_rgb(84, 112, 144), Color32::from_rgb(26, 38, 58), 47);
    let cx = body.center().x;
    let t = ui.input(|i| i.time) as f32;

    let knob = |p, d| {
        Knob::new(p, setter).diameter(d).style(KnobStyle::Cream).accent(theme::SOFT_AMBER).label_color(theme::CREAM)
    };
    for (i, p) in [&params.decay, &params.size, &params.mix].into_iter().enumerate() {
        let k = knob(p, 52.0);
        rage_ui::place(ui, Pos2::new(cx - 100.0 + 100.0 * i as f32, 108.0), k.size(), k);
    }
    for (i, p) in [&params.tone, &params.predelay].into_iter().enumerate() {
        let k = knob(p, 40.0);
        rage_ui::place(ui, Pos2::new(cx - 55.0 + 110.0 * i as f32, 212.0), k.size(), k);
    }

    // Night-sky art panel.
    let art = Rect::from_min_max(Pos2::new(inner.left() + 4.0, 280.0), Pos2::new(inner.right() - 4.0, 400.0));
    paint::rounded_gradient(&painter, art, 10.0, Color32::from_rgb(8, 12, 24), Color32::from_rgb(30, 42, 66));
    let sky = painter.with_clip_rect(art.shrink(2.0));
    let mut rng = Lcg::new(7);
    for i in 0..40 {
        let p = Pos2::new(art.left() + rng.next() * art.width(), art.top() + rng.next() * art.height() * 0.8);
        let tw = 0.5 + 0.5 * (t * (0.8 + rng.next() * 2.0) + i as f32).sin();
        sky.circle_filled(p, 0.6 + rng.next() * 1.0, alpha(theme::CREAM, 0.25 + 0.6 * tw * rng.next()));
    }
    // Crescent moon: a cream disc with a sky-coloured disc taken out of it.
    let moon = Pos2::new(art.right() - 46.0, art.top() + 34.0);
    paint::radial_glow(&sky, moon, Vec2::splat(42.0), theme::CREAM, 0.18);
    paint::crescent(&sky, moon, 16.0, Vec2::new(7.0, -5.0), 14.5, theme::CREAM);
    paint::glow_text(
        &painter,
        art.center() + Vec2::new(-10.0, -4.0),
        Align2::CENTER_CENTER,
        "After Hours",
        theme::script(42.0),
        theme::CREAM,
        Color32::from_rgb(90, 140, 210),
        3.0,
    );
    painter.text(
        art.center_bottom() + Vec2::new(0.0, -14.0),
        Align2::CENTER_CENTER,
        "L A T E   N I G H T   R E V E R B",
        theme::label(12.0),
        alpha(theme::CREAM, 0.75),
    );

    let engaged = !params.bypass.value();
    let lvl = (tail.load(Ordering::Relaxed) * 3.0).min(1.0);
    widgets::led(
        &painter,
        Pos2::new(cx, 428.0),
        6.5,
        Color32::from_rgb(120, 180, 255),
        if engaged { 0.5 + 0.5 * lvl } else { 0.0 },
    );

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
