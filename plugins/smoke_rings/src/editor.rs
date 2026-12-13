//! Smoke Rings UI (modern): smoky-blue card, smoke rings drifting behind the script logo, ring
//! knobs with cream caps, and a power button that blinks in time with the delay.

use crate::SmokeRingsParams;
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui};
use rage_ui::egui::{Align2, Color32, Pos2, Rect, Stroke, Vec2};
use rage_ui::modern::{self, PowerButton, RingKnob, VELVET};
use rage_ui::paint;
use rage_ui::theme::{self, alpha};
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
    let pal = VELVET;
    let painter = ui.painter().clone();
    let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH as f32, HEIGHT as f32));
    let body = modern::pedal_shell(&painter, full, &pal);
    let cx = body.center().x;
    let t = ui.input(|i| i.time) as f32;

    // Header: rings of smoke drifting up behind the logo.
    let head = Rect::from_min_max(body.left_top(), Pos2::new(body.right(), body.top() + 140.0));
    let clip = painter.with_clip_rect(Rect::from_min_max(
        head.left_top() + Vec2::new(10.0, 10.0),
        head.right_bottom() - Vec2::new(10.0, 0.0),
    ));
    for k in 0..5 {
        let phase = (t * 0.07 + k as f32 * 0.2).fract();
        let c = Pos2::new(
            head.left() + 50.0 + 55.0 * k as f32 + 10.0 * (t * 0.5 + k as f32).sin(),
            head.bottom() - phase * head.height(),
        );
        let r = 10.0 + phase * 28.0;
        let a = 0.22 * (1.0 - phase);
        let pts: Vec<Pos2> = (0..48)
            .map(|i| {
                let ang = i as f32 / 48.0 * std::f32::consts::TAU;
                c + Vec2::new(ang.cos() * r * 1.5, ang.sin() * r * 0.5)
            })
            .collect();
        clip.add(egui::Shape::closed_line(pts, Stroke::new(1.5_f32, alpha(pal.text, a))));
    }
    paint::glow_text(
        &painter,
        Pos2::new(cx, head.top() + 60.0),
        Align2::CENTER_CENTER,
        "Smoke Rings",
        theme::script(40.0),
        pal.text,
        Color32::from_rgb(90, 140, 210),
        2.5,
    );
    painter.text(
        Pos2::new(cx, head.top() + 106.0),
        Align2::CENTER_CENTER,
        "ANALOG DELAY",
        theme::label(13.0),
        pal.muted,
    );
    modern::divider(
        &painter,
        Pos2::new(body.left() + 24.0, head.bottom()),
        Pos2::new(body.right() - 24.0, head.bottom()),
        &pal,
    );

    for (i, p) in [&params.time, &params.repeats, &params.mix].into_iter().enumerate() {
        let k = RingKnob::new(p, setter, &pal).diameter(50.0);
        rage_ui::place(ui, Pos2::new(cx - 100.0 + 100.0 * i as f32, 222.0), k.size(), k);
    }
    for (i, p) in [&params.tone, &params.wobble].into_iter().enumerate() {
        let k = RingKnob::new(p, setter, &pal).diameter(40.0);
        rage_ui::place(ui, Pos2::new(cx - 55.0 + 110.0 * i as f32, 340.0), k.size(), k);
    }

    // The button glow blinks with the delay time and swells with the repeats.
    let period = (params.time.value() / 1000.0).max(0.03);
    let beat: f32 = if (t % period) < 0.06 { 1.0 } else { 0.0 };
    let lvl = wet.load(Ordering::Relaxed).min(1.0);
    let pb = PowerButton::new(&params.bypass, setter, &pal).pulse(beat.max(lvl));
    rage_ui::place(ui, Pos2::new(cx, 462.0), pb.size(), pb);
}
