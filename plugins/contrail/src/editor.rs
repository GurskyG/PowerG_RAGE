//! Contrail UI (Luxe series, ice-blue accent): a glass display drawing the live comb-filter
//! response of both channels as the notches sweep, and one bank of machined knobs.

use crate::{ContrailParams, Meters};
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui};
use rage_ui::egui::{Align2, Color32, Pos2, Rect, Vec2};
use rage_ui::luxe;
use rage_ui::modern::{Palette, PowerButton, RingKnob};
use rage_ui::theme::{self, alpha};
use std::f32::consts::TAU;
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub const WIDTH: u32 = 800;
pub const HEIGHT: u32 = 440;

const ICE: Color32 = Color32::from_rgb(140, 205, 255);
const ICE_LIGHT: Color32 = Color32::from_rgb(214, 238, 255);
pub const PALETTE: Palette = luxe::with_accent(ICE, ICE_LIGHT);

pub fn create(params: Arc<ContrailParams>, meters: Arc<Meters>) -> Option<Box<dyn Editor>> {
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

fn draw(ui: &mut egui::Ui, params: &ContrailParams, setter: &ParamSetter, meters: &Meters) {
    let pal = PALETTE;
    let painter = ui.painter().clone();
    let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH as f32, HEIGHT as f32));
    luxe::faceplate(&painter, full, &pal, 23);
    luxe::nameplate(&painter, Pos2::new(WIDTH as f32 / 2.0, 62.0), "CONTRAIL", "STEREO FLANGER", &pal);

    // ---- Comb display ----
    let scr = Rect::from_min_max(Pos2::new(50.0, 106.0), Pos2::new(750.0, 232.0));
    let area = luxe::screen(&painter, scr, &pal);
    let (lo, hi) = (40.0, 18000.0);
    luxe::freq_grid(&painter.with_clip_rect(area), area, lo, hi, 24.0, &pal);
    let mix = params.mix.value() / 10.0;
    let g = params.regen.value() / 100.0 * 0.95;
    let curves = [(meters.delay_r.load(Ordering::Relaxed), luxe::GOLD), (meters.delay_l.load(Ordering::Relaxed), ICE)];
    let clip = painter.with_clip_rect(area);
    for (k, (d_ms, col)) in curves.into_iter().enumerate() {
        // Before audio runs, fall back to the manual setting.
        let d = if d_ms > 0.0 { d_ms } else { params.manual.value() } * 0.001;
        let pts: Vec<Pos2> = (0..=300)
            .map(|i| {
                let x = area.left() + area.width() * i as f32 / 300.0;
                let f = luxe::x_to_freq(area, x, lo, hi);
                let db = comb_db(f, d, mix, g).clamp(-24.0, 24.0);
                Pos2::new(x, area.center().y - db / 24.0 * area.height() * 0.5)
            })
            .collect();
        if k == 1 {
            luxe::fill_under(&clip, &pts, area.bottom(), col, 0.12);
        }
        luxe::glow_line(&clip, pts, alpha(col, if k == 1 { 1.0 } else { 0.55 }), 1.5);
    }
    // Delay readout.
    let d_l = meters.delay_l.load(Ordering::Relaxed);
    let d_show = if d_l > 0.0 { d_l } else { params.manual.value() };
    luxe::readout(
        &painter,
        area.left_top() + Vec2::new(8.0, 4.0),
        Align2::LEFT_TOP,
        &format!("{d_show:.2}"),
        "ms",
        &pal,
    );
    luxe::spaced_text(
        &painter,
        area.right_top() + Vec2::new(-8.0, 6.0),
        Align2::RIGHT_TOP,
        "L",
        theme::label(11.0),
        ICE,
        2.0,
    );
    luxe::spaced_text(
        &painter,
        area.right_top() + Vec2::new(-24.0, 6.0),
        Align2::RIGHT_TOP,
        "R",
        theme::label(11.0),
        luxe::GOLD,
        2.0,
    );
    luxe::glass(&painter, scr);

    // ---- Controls ----
    let bank = Rect::from_min_max(Pos2::new(50.0, 246.0), Pos2::new(640.0, 392.0));
    let side = Rect::from_min_max(Pos2::new(656.0, 246.0), Pos2::new(750.0, 392.0));
    luxe::recess(&painter, bank, &pal);
    luxe::recess(&painter, side, &pal);
    luxe::section(&painter, bank.left_top() + Vec2::new(16.0, 18.0), "SWEEP", &pal);
    let ks = [&params.rate, &params.depth, &params.manual, &params.regen, &params.mix, &params.width];
    let step = bank.width() / ks.len() as f32;
    for (i, p) in ks.into_iter().enumerate() {
        let k = RingKnob::new(p, setter, &pal).diameter(44.0).knurl(true).ticks(11).bipolar(i == 3);
        rage_ui::place(ui, Pos2::new(bank.left() + step * (i as f32 + 0.5), bank.center().y + 10.0), k.size(), k);
    }
    let lvl = meters.level.load(Ordering::Relaxed);
    let pb = PowerButton::new(&params.bypass, setter, &pal).diameter(48.0).pulse((lvl * 2.0).min(1.0));
    rage_ui::place(ui, side.center() + Vec2::new(0.0, 4.0), pb.size(), pb);

    luxe::engraved(
        &painter,
        Pos2::new(WIDTH as f32 / 2.0, HEIGHT as f32 - 34.0),
        Align2::CENTER_CENTER,
        "POWERG  ·  LUXE SERIES  ·  MODEL CT-1",
        9.5,
        alpha(pal.muted, 0.7),
        2.5,
    );
}

/// Magnitude (dB) of the flanger at `f` Hz: dry·(1-m) + m·z^-d / (1 - g·z^-d).
fn comb_db(f: f32, d: f32, m: f32, g: f32) -> f32 {
    let w = TAU * f * d;
    let (c, s) = (w.cos(), -w.sin());
    // Wet = e^{-jw} / (1 - g e^{-jw})
    let (den_r, den_i) = (1.0 - g * c, -g * s);
    let den = den_r * den_r + den_i * den_i;
    let wet_r = (c * den_r + s * den_i) / den;
    let wet_i = (s * den_r - c * den_i) / den;
    let r = (1.0 - m) + m * wet_r;
    let i = m * wet_i;
    10.0 * (r * r + i * i).max(1e-6).log10()
}
