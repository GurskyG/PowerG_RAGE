//! Razorback pedal UI: crimson enclosure, glowing logo, claw marks, three big knobs, a mini Tight
//! knob, a SMOOTH/RAZOR toggle, an LED that pulses with the signal, and a stomp switch.

use crate::RazorbackParams;
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui};
use rage_ui::egui::{Align2, Color32, Pos2, Rect, Vec2};
use rage_ui::paint;
use rage_ui::theme::{self, alpha};
use rage_ui::widgets::{self, Footswitch, Knob, KnobStyle, ToggleSwitch};
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub const WIDTH: u32 = 360;
pub const HEIGHT: u32 = 580;

pub fn create(params: Arc<RazorbackParams>, out_level: Arc<AtomicF32>) -> Option<Box<dyn Editor>> {
    create_egui_editor(
        params.editor_state.clone(),
        (),
        |ctx, _| theme::install(ctx),
        move |ctx, setter, _| {
            rage_ui::canvas(ctx, |ui| draw(ui, &params, setter, &out_level));
            ctx.request_repaint();
        },
    )
}

fn draw(ui: &mut egui::Ui, params: &RazorbackParams, setter: &ParamSetter, out_level: &AtomicF32) {
    let painter = ui.painter().clone();
    let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH as f32, HEIGHT as f32));
    paint::gradient_rect(&painter, full, Color32::from_rgb(24, 20, 22), Color32::from_rgb(6, 6, 8));

    let body = full.shrink2(Vec2::new(22.0, 20.0));
    let inner = paint::pedal_enclosure(&painter, body, Color32::from_rgb(128, 14, 22), Color32::from_rgb(38, 4, 8), 7);
    let cx = body.center().x;

    // Black graphic panel behind the logo, with claw marks tearing through it.
    let art = Rect::from_min_max(Pos2::new(inner.left() + 4.0, 248.0), Pos2::new(inner.right() - 4.0, 380.0));
    paint::rounded_gradient(&painter, art, 10.0, Color32::from_rgb(14, 12, 14), Color32::from_rgb(30, 10, 12));
    paint::claw_marks(
        &painter.with_clip_rect(art),
        Pos2::new(cx + 70.0, art.center().y),
        150.0,
        alpha(theme::RAGE_RED, 0.55),
    );
    paint::glow_text(
        &painter,
        Pos2::new(cx, art.center().y - 10.0),
        Align2::CENTER_CENTER,
        "Razorback",
        theme::logo(58.0),
        theme::BONE,
        theme::RAGE_RED,
        9.0,
    );
    painter.text(
        Pos2::new(cx, art.bottom() - 20.0),
        Align2::CENTER_CENTER,
        "T I G H T   O V E R D R I V E",
        theme::label(13.0),
        alpha(theme::BONE, 0.8),
    );

    // Knobs.
    let big = 58.0;
    let row1 = 112.0;
    let knob = |p| Knob::new(p, setter).diameter(big).style(KnobStyle::Pedal).accent(theme::HOT_YELLOW);
    let k = knob(&params.drive);
    rage_ui::place(ui, Pos2::new(cx - 100.0, row1), k.size(), k);
    let k = knob(&params.tone);
    rage_ui::place(ui, Pos2::new(cx, row1), k.size(), k);
    let k = knob(&params.level);
    rage_ui::place(ui, Pos2::new(cx + 100.0, row1), k.size(), k);

    let k = Knob::new(&params.tight, setter).diameter(36.0).style(KnobStyle::Mini).accent(theme::EMBER);
    rage_ui::place(ui, Pos2::new(cx - 60.0, 202.0), k.size(), k);
    rage_ui::place(
        ui,
        Pos2::new(cx + 60.0, 200.0),
        Vec2::new(48.0, 86.0),
        ToggleSwitch::new(&params.razor, setter, "RAZOR", "SMOOTH"),
    );

    // LED: lit when engaged, flickers brighter with the signal.
    let engaged = !params.bypass.value();
    let lvl = out_level.load(Ordering::Relaxed).min(1.0);
    let led_level = if engaged { 0.65 + 0.35 * lvl } else { 0.0 };
    widgets::led(&painter, Pos2::new(cx, 410.0), 6.5, theme::RAGE_RED, led_level);

    // Stomp switch.
    rage_ui::place(ui, Pos2::new(cx, 480.0), Vec2::splat(74.0), Footswitch::new(&params.bypass, setter));
    paint::engraved_text(
        &painter,
        Pos2::new(cx, body.bottom() - 14.0),
        Align2::CENTER_CENTER,
        "PowerG  RAGE",
        theme::label(11.0),
        alpha(theme::BONE, 0.6),
    );
}
