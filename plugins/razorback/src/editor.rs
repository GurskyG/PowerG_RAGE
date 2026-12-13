//! Razorback UI (modern): dark card with a red header glow and faint claw marks, the logo, ring
//! knobs, a SMOOTH/RAZOR pill switch and a power button that pulses with the signal.

use crate::RazorbackParams;
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui};
use rage_ui::egui::{Align2, Pos2, Rect, Vec2};
use rage_ui::modern::{self, PillSwitch, PowerButton, RingKnob, RAGE};
use rage_ui::paint;
use rage_ui::theme::{self, alpha};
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
    let pal = RAGE;
    let painter = ui.painter().clone();
    let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH as f32, HEIGHT as f32));
    let body = modern::pedal_shell(&painter, full, &pal);
    let cx = body.center().x;

    // Header art: red glow and faint claw marks behind the logo.
    let head = Rect::from_min_max(body.left_top(), Pos2::new(body.right(), body.top() + 140.0));
    let clip = painter.with_clip_rect(Rect::from_min_max(
        head.left_top() + Vec2::new(10.0, 10.0),
        head.right_bottom() - Vec2::new(10.0, 0.0),
    ));
    paint::radial_glow(&painter, Pos2::new(cx, head.top() + 60.0), Vec2::new(160.0, 70.0), pal.accent, 0.2);
    paint::claw_marks(&clip, Pos2::new(cx + 95.0, head.center().y + 6.0), 130.0, alpha(pal.accent, 0.16));
    paint::glow_text(
        &painter,
        Pos2::new(cx, head.top() + 62.0),
        Align2::CENTER_CENTER,
        "Razorback",
        theme::logo(54.0),
        pal.text,
        pal.accent,
        3.0,
    );
    painter.text(
        Pos2::new(cx, head.top() + 106.0),
        Align2::CENTER_CENTER,
        "TIGHT OVERDRIVE",
        theme::label(13.0),
        pal.muted,
    );
    modern::divider(
        &painter,
        Pos2::new(body.left() + 24.0, head.bottom()),
        Pos2::new(body.right() - 24.0, head.bottom()),
        &pal,
    );

    for (i, p) in [&params.drive, &params.tone, &params.level].into_iter().enumerate() {
        let k = RingKnob::new(p, setter, &pal).diameter(50.0);
        rage_ui::place(ui, Pos2::new(cx - 100.0 + 100.0 * i as f32, 222.0), k.size(), k);
    }
    let k = RingKnob::new(&params.tight, setter, &pal).diameter(38.0);
    rage_ui::place(ui, Pos2::new(cx - 78.0, 344.0), k.size(), k);
    let sw = PillSwitch::new(&params.razor, setter, "SMOOTH", "RAZOR", &pal).width(150.0);
    rage_ui::place(ui, Pos2::new(cx + 62.0, 330.0), sw.size(), sw);
    painter.text(Pos2::new(cx + 62.0, 358.0), Align2::CENTER_CENTER, "CLIPPING", theme::label(12.0), pal.muted);

    let lvl = out_level.load(Ordering::Relaxed).min(1.0);
    let pb = PowerButton::new(&params.bypass, setter, &pal).pulse(lvl);
    rage_ui::place(ui, Pos2::new(cx, 462.0), pb.size(), pb);
}
