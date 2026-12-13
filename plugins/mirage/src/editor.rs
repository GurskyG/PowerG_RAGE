//! Mirage UI (Luxe series): graphite faceplate with gold trim, a glass display that draws the
//! echo pattern (left and right taps, ping-pong) with the phaser sweep shimmering over it, and two
//! recessed control banks.

use crate::{Meters, MirageParams};
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui};
use rage_ui::egui::{Align2, Color32, Pos2, Rect, Stroke, Vec2};
use rage_ui::luxe::{self, LedButton};
use rage_ui::modern::{PowerButton, RingKnob};
use rage_ui::paint;
use rage_ui::theme::{self, alpha};
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub const WIDTH: u32 = 800;
pub const HEIGHT: u32 = 440;

/// The phaser's colour: a cool violet against the gold.
const VIOLET: Color32 = Color32::from_rgb(176, 140, 255);

pub fn create(params: Arc<MirageParams>, meters: Arc<Meters>) -> Option<Box<dyn Editor>> {
    create_egui_editor(
        params.editor_state.clone(),
        (),
        |ctx, _| theme::install(ctx),
        move |ctx, setter, _| {
            rage_ui::canvas(ctx, |ui| draw(ui, &params, setter, &meters));
            ctx.request_repaint();
        },
    )
}

fn draw(ui: &mut egui::Ui, params: &MirageParams, setter: &ParamSetter, meters: &Meters) {
    let pal = luxe::LUXE;
    let painter = ui.painter().clone();
    let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH as f32, HEIGHT as f32));
    luxe::faceplate(&painter, full, &pal, 11);
    let t = ui.input(|i| i.time) as f32;

    luxe::nameplate(&painter, Pos2::new(WIDTH as f32 / 2.0, 62.0), "MIRAGE", "STEREO DELAY  ·  PHASE ENGINE", &pal);

    // ---- Display ----
    let scr = Rect::from_min_max(Pos2::new(50.0, 106.0), Pos2::new(500.0, 232.0));
    let area = luxe::screen(&painter, scr, &pal);
    draw_echoes(&painter, area, params, meters, t, &pal);
    luxe::glass(&painter, scr);

    // ---- Switches and power ----
    let side = Rect::from_min_max(Pos2::new(516.0, 106.0), Pos2::new(750.0, 232.0));
    luxe::recess(&painter, side, &pal);
    let b = LedButton::new(&params.ping_pong, setter, "PING-PONG", &pal).size(Vec2::new(120.0, 30.0));
    rage_ui::place(ui, Pos2::new(side.left() + 76.0, side.top() + 40.0), b.get_size(), b);
    let b = LedButton::new(&params.phase_on, setter, "PHASER", &pal).size(Vec2::new(120.0, 30.0)).color(VIOLET);
    rage_ui::place(ui, Pos2::new(side.left() + 76.0, side.top() + 86.0), b.get_size(), b);
    let lvl = meters.wet_l.load(Ordering::Relaxed).max(meters.wet_r.load(Ordering::Relaxed));
    let pb = PowerButton::new(&params.bypass, setter, &pal).diameter(50.0).pulse((lvl * 3.0).min(1.0));
    rage_ui::place(ui, Pos2::new(side.right() - 52.0, side.center().y + 2.0), pb.size(), pb);

    // ---- Control banks ----
    let delay = Rect::from_min_max(Pos2::new(50.0, 246.0), Pos2::new(500.0, 392.0));
    let phase = Rect::from_min_max(Pos2::new(516.0, 246.0), Pos2::new(750.0, 392.0));
    luxe::recess(&painter, delay, &pal);
    luxe::recess(&painter, phase, &pal);
    luxe::section(&painter, delay.left_top() + Vec2::new(16.0, 18.0), "ECHO", &pal);
    luxe::section(&painter, phase.left_top() + Vec2::new(16.0, 18.0), "PHASE", &pal);

    let row = delay.center().y + 10.0;
    let echo = [&params.time, &params.feedback, &params.tone, &params.modulation, &params.mix];
    let step = delay.width() / echo.len() as f32;
    for (i, p) in echo.into_iter().enumerate() {
        let k = knob(p, setter, &pal);
        rage_ui::place(ui, Pos2::new(delay.left() + step * (i as f32 + 0.5), row), k.size(), k);
    }
    let ph = [&params.phase_rate, &params.phase_depth, &params.phase_res];
    let step = phase.width() / ph.len() as f32;
    for (i, p) in ph.into_iter().enumerate() {
        let k = knob(p, setter, &pal).accent(VIOLET).label(["RATE", "DEPTH", "RES"][i]);
        rage_ui::place(ui, Pos2::new(phase.left() + step * (i as f32 + 0.5), row), k.size(), k);
    }

    // Serial plate, bottom centre.
    luxe::engraved(
        &painter,
        Pos2::new(WIDTH as f32 / 2.0, HEIGHT as f32 - 34.0),
        Align2::CENTER_CENTER,
        "POWERG  ·  LUXE SERIES  ·  MODEL MR-2",
        9.5,
        alpha(pal.muted, 0.7),
        2.5,
    );
}

fn knob<'a>(
    p: &'a FloatParam,
    setter: &'a ParamSetter<'a>,
    pal: &rage_ui::modern::Palette,
) -> RingKnob<'a, FloatParam> {
    RingKnob::new(p, setter, pal).diameter(44.0).knurl(true).ticks(11)
}

/// Echo pattern: the dry hit and up to ten repeats, left above the centre line and right below,
/// each shrinking with the feedback. A scan line travels at the delay tempo and the phaser sweep
/// rides over the repeats.
fn draw_echoes(
    painter: &egui::Painter,
    area: Rect,
    params: &MirageParams,
    meters: &Meters,
    t: f32,
    pal: &rage_ui::modern::Palette,
) {
    let time = params.time.value();
    let fb = (params.feedback.value() / 10.0).powf(1.1);
    let ping = params.ping_pong.value();
    let phase_on = params.phase_on.value();

    // Readout.
    luxe::readout(painter, area.left_top() + Vec2::new(6.0, 2.0), Align2::LEFT_TOP, &format!("{time:.0}"), "ms", pal);
    let bpm = 60000.0 / time;
    painter.text(
        area.left_top() + Vec2::new(8.0, 42.0),
        Align2::LEFT_TOP,
        format!("{bpm:.0} BPM  ¼"),
        theme::label(11.0),
        alpha(pal.muted, 0.85),
    );
    let mode = if ping { "PING-PONG" } else { "STEREO" };
    luxe::spaced_text(
        painter,
        area.right_top() + Vec2::new(-6.0, 6.0),
        Align2::RIGHT_TOP,
        mode,
        theme::label(10.5),
        pal.accent,
        2.0,
    );
    if phase_on {
        luxe::spaced_text(
            painter,
            area.right_top() + Vec2::new(-6.0, 22.0),
            Align2::RIGHT_TOP,
            "PHASE",
            theme::label(10.5),
            VIOLET,
            2.0,
        );
    }

    // Timeline.
    let tl = Rect::from_min_max(
        Pos2::new(area.left() + 110.0, area.top() + 8.0),
        Pos2::new(area.right() - 8.0, area.bottom() - 6.0),
    );
    let mid = tl.center().y;
    painter.line_segment(
        [Pos2::new(tl.left(), mid), Pos2::new(tl.right(), mid)],
        Stroke::new(1.0_f32, alpha(pal.muted, 0.2)),
    );
    let repeats = 8;
    let window = time * (repeats as f32 + 0.6);
    let half = tl.height() * 0.46;
    let x_of = |ms: f32| tl.left() + 6.0 + (tl.width() - 12.0) * ms / window;
    // Scan line.
    let scan_ms = (t * 1000.0) % window;
    let sx = x_of(scan_ms);
    paint::radial_glow(painter, Pos2::new(sx, mid), Vec2::new(10.0, half), pal.accent, 0.10);

    // Dry hit.
    let dry_x = x_of(0.0);
    luxe::glow_line(
        painter,
        vec![Pos2::new(dry_x, mid - half * 0.9), Pos2::new(dry_x, mid + half * 0.9)],
        theme::mix(pal.text, pal.muted, 0.4),
        1.2,
    );
    for n in 1..=repeats {
        let x = x_of(n as f32 * time);
        let a = fb.powi(n - 1);
        if a < 0.02 {
            break;
        }
        // Light up as the scan line passes.
        let flash = (1.0 - ((scan_ms - n as f32 * time).abs() / (time * 0.3)).min(1.0)).max(0.0);
        let col = theme::mix(pal.accent, luxe::GOLD_LIGHT, flash);
        let sides: &[f32] = if ping {
            if n % 2 == 1 {
                &[-1.0]
            } else {
                &[1.0]
            }
        } else {
            &[-1.0, 1.0]
        };
        for &s in sides {
            let h = half * 0.9 * a;
            let bar = Rect::from_two_pos(Pos2::new(x - 3.0, mid), Pos2::new(x + 3.0, mid + s * h));
            paint::radial_glow(painter, bar.center(), Vec2::new(10.0, h * 0.7 + 4.0), col, 0.18 + 0.3 * flash);
            painter.rect_filled(bar, 2.0, alpha(col, 0.85));
            painter.circle_filled(Pos2::new(x, mid + s * h), 3.2, luxe::GOLD_LIGHT);
        }
    }
    painter.text(
        Pos2::new(tl.left() + 2.0, tl.top() + 2.0),
        Align2::LEFT_TOP,
        "L",
        theme::label(10.0),
        alpha(pal.muted, 0.7),
    );
    painter.text(
        Pos2::new(tl.left() + 2.0, tl.bottom() - 2.0),
        Align2::LEFT_BOTTOM,
        "R",
        theme::label(10.0),
        alpha(pal.muted, 0.7),
    );

    // Phaser sweep: a shimmering band riding across the repeats.
    if phase_on {
        let depth = params.phase_depth.value() / 10.0;
        let rate = params.phase_rate.value();
        let sweep = meters.sweep.load(Ordering::Relaxed);
        let band = Rect::from_min_max(Pos2::new(tl.left(), mid - half), Pos2::new(tl.right(), mid + half));
        let cycles = (rate * 1.5).clamp(0.6, 5.0);
        luxe::lfo_wave(painter, band, cycles, -t * rate.min(2.0) * 0.5, 0.25 + 0.6 * depth, alpha(VIOLET, 0.55));
        let y = mid + (sweep - 0.5) * 2.0 * half;
        paint::radial_glow(painter, Pos2::new(tl.right() - 8.0, y), Vec2::splat(9.0), VIOLET, 0.8);
    }
}
