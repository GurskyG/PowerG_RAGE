//! After Hours UI (modern): smoky-blue card with a night sky, crescent moon and twinkling stars
//! behind the script logo, ring knobs with cream caps, and a power button that glows with the
//! tail.

use crate::AfterHoursParams;
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui};
use rage_ui::egui::{Align2, Color32, Pos2, Rect, Vec2};
use rage_ui::modern::{self, PowerButton, RingKnob, VELVET};
use rage_ui::paint::{self, Lcg};
use rage_ui::theme::{self, alpha};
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
    let pal = VELVET;
    let painter = ui.painter().clone();
    let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH as f32, HEIGHT as f32));
    let body = modern::pedal_shell(&painter, full, &pal);
    let cx = body.center().x;
    let t = ui.input(|i| i.time) as f32;

    // Header: night sky.
    let head = Rect::from_min_max(body.left_top(), Pos2::new(body.right(), body.top() + 140.0));
    let sky = painter.with_clip_rect(Rect::from_min_max(
        head.left_top() + Vec2::new(10.0, 10.0),
        head.right_bottom() - Vec2::new(10.0, 0.0),
    ));
    let mut rng = Lcg::new(7);
    for i in 0..36 {
        let p = Pos2::new(head.left() + rng.next() * head.width(), head.top() + rng.next() * head.height() * 0.9);
        let tw = 0.5 + 0.5 * (t * (0.8 + rng.next() * 2.0) + i as f32).sin();
        sky.circle_filled(p, 0.6 + rng.next(), alpha(pal.text, 0.15 + 0.5 * tw * rng.next()));
    }
    let moon = Pos2::new(head.right() - 44.0, head.top() + 36.0);
    paint::radial_glow(&sky, moon, Vec2::splat(40.0), pal.text, 0.14);
    paint::crescent(&sky, moon, 13.0, Vec2::new(6.0, -4.0), 12.0, pal.text);
    paint::glow_text(
        &painter,
        Pos2::new(cx - 6.0, head.top() + 62.0),
        Align2::CENTER_CENTER,
        "After Hours",
        theme::script(40.0),
        pal.text,
        Color32::from_rgb(90, 140, 210),
        2.5,
    );
    painter.text(
        Pos2::new(cx, head.top() + 106.0),
        Align2::CENTER_CENTER,
        "LATE NIGHT REVERB",
        theme::label(13.0),
        pal.muted,
    );
    modern::divider(
        &painter,
        Pos2::new(body.left() + 24.0, head.bottom()),
        Pos2::new(body.right() - 24.0, head.bottom()),
        &pal,
    );

    for (i, p) in [&params.decay, &params.size, &params.mix].into_iter().enumerate() {
        let k = RingKnob::new(p, setter, &pal).diameter(50.0);
        rage_ui::place(ui, Pos2::new(cx - 100.0 + 100.0 * i as f32, 222.0), k.size(), k);
    }
    for (i, p) in [&params.tone, &params.predelay].into_iter().enumerate() {
        let k = RingKnob::new(p, setter, &pal).diameter(40.0);
        rage_ui::place(ui, Pos2::new(cx - 55.0 + 110.0 * i as f32, 340.0), k.size(), k);
    }

    let lvl = (tail.load(Ordering::Relaxed) * 3.0).min(1.0);
    let pb = PowerButton::new(&params.bypass, setter, &pal).pulse(lvl);
    rage_ui::place(ui, Pos2::new(cx, 462.0), pb.size(), pb);
}
