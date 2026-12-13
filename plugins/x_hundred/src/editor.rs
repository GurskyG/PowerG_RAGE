//! X-Hundred UI: a Luxe faceplate in ember and ice. The top row follows the front panel
//! (Rhythm, Lead, active tone, master section); the middle row holds the graphic EQ with a live
//! response screen, the footswitch functions and the rear-panel switches; the shared cab unit
//! sits at the bottom.

use crate::amp::{self, GEQ_FREQS, GEQ_RANGE_DB};
use crate::{Meters, XHundredParams};
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui};
use rage_dsp::cab::CabLoader;
use rage_ui::cab_rack::{self, RackMeters};
use rage_ui::egui::{Align2, Color32, Pos2, Rect, Stroke, Vec2};
use rage_ui::luxe::{self, Fader, LedButton, Selector};
use rage_ui::modern::{Palette, PillSwitch, RingKnob};
use rage_ui::theme::{self, alpha};
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub const WIDTH: u32 = 1200;
pub const HEIGHT: u32 = 790;

const EMBER: Color32 = Color32::from_rgb(255, 122, 56);
const EMBER_LIGHT: Color32 = Color32::from_rgb(255, 196, 128);
const ICE: Color32 = Color32::from_rgb(110, 206, 255);
const PAL: Palette = luxe::with_accent(EMBER, EMBER_LIGHT);

pub fn create(params: Arc<XHundredParams>, meters: Arc<Meters>, loader: Arc<CabLoader>) -> Option<Box<dyn Editor>> {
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

fn knob<'a>(p: &'a FloatParam, setter: &'a ParamSetter<'a>, d: f32, accent: Color32) -> RingKnob<'a, FloatParam> {
    RingKnob::new(p, setter, &PAL).diameter(d).knurl(true).ticks(11).accent(accent)
}

fn put_knob(ui: &mut egui::Ui, c: Pos2, k: RingKnob<FloatParam>) {
    let s = k.size();
    rage_ui::place(ui, c, s, k);
}

fn draw(ui: &mut egui::Ui, params: &XHundredParams, setter: &ParamSetter, meters: &Meters, loader: &Arc<CabLoader>) {
    let painter = ui.painter().clone();
    let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH as f32, HEIGHT as f32));
    let inner = luxe::faceplate(&painter, full, &PAL, 23);
    let lead = params.lead.value();
    let standby = params.standby.value();
    let out = meters.output.load(Ordering::Relaxed);

    // ---- Header ----
    luxe::nameplate(
        &painter,
        Pos2::new(WIDTH as f32 / 2.0, 66.0),
        "X-HUNDRED",
        "TWO CHANNEL  ·  100 WATT  ·  ALL TUBE",
        &PAL,
    );
    let ch = PillSwitch::new(&params.lead, setter, "RHYTHM", "LEAD", &PAL).width(176.0);
    luxe::engraved(
        &painter,
        Pos2::new(inner.left() + 30.0, 46.0),
        Align2::LEFT_CENTER,
        "CHANNEL",
        10.5,
        PAL.muted,
        2.5,
    );
    rage_ui::place(ui, Pos2::new(inner.left() + 118.0, 76.0), ch.size(), ch);
    luxe::led(&painter, Pos2::new(inner.left() + 220.0, 76.0), if lead { EMBER } else { ICE }, 1.0);

    luxe::engraved(
        &painter,
        Pos2::new(inner.right() - 30.0, 46.0),
        Align2::RIGHT_CENTER,
        "POWER",
        10.5,
        PAL.muted,
        2.5,
    );
    let sb = Selector::new(&params.standby, setter, &["OPERATE", "STANDBY"], &PAL).size(Vec2::new(200.0, 28.0));
    rage_ui::place(ui, Pos2::new(inner.right() - 130.0, 76.0), sb.get_size(), sb);
    let pilot = if standby { 0.25 } else { 0.65 + 0.35 * (out * 3.0).min(1.0) };
    jewel(&painter, Pos2::new(inner.right() - 250.0, 76.0), pilot);

    // ---- Row 1: the front panel ----
    let top = 118.0;
    let bottom = 338.0;
    let row = 238.0;
    let rhythm = Rect::from_min_max(Pos2::new(inner.left(), top), Pos2::new(inner.left() + 220.0, bottom));
    let lead_r = Rect::from_min_max(Pos2::new(rhythm.right() + 10.0, top), Pos2::new(rhythm.right() + 330.0, bottom));
    let tone = Rect::from_min_max(Pos2::new(lead_r.right() + 10.0, top), Pos2::new(lead_r.right() + 380.0, bottom));
    let master = Rect::from_min_max(Pos2::new(tone.right() + 10.0, top), Pos2::new(inner.right(), bottom));
    for r in [rhythm, lead_r, tone, master] {
        luxe::recess(&painter, r, &PAL);
    }
    channel_glow(&painter, rhythm, ICE, !lead);
    channel_glow(&painter, lead_r, EMBER, lead);
    section(&painter, rhythm, "RHYTHM", ICE);
    section(&painter, lead_r, "LEAD", EMBER);
    section(&painter, tone, "TONE", PAL.accent);
    section(&painter, master, "MASTER", PAL.accent);

    let bright = LedButton::new(&params.bright, setter, "BRIGHT", &PAL).color(ICE).size(Vec2::new(86.0, 26.0));
    rage_ui::place(ui, Pos2::new(rhythm.left() + 58.0, row + 2.0), bright.get_size(), bright);
    put_knob(ui, Pos2::new(rhythm.right() - 58.0, row), knob(&params.rhythm_volume, setter, 60.0, ICE).label("VOLUME"));

    put_knob(ui, Pos2::new(lead_r.left() + 70.0, row), knob(&params.drive, setter, 60.0, EMBER));
    let gain = LedButton::new(&params.gain_switch, setter, "GAIN", &PAL).color(EMBER).size(Vec2::new(80.0, 26.0));
    rage_ui::place(ui, Pos2::new(lead_r.center().x, row + 2.0), gain.get_size(), gain);
    put_knob(ui, Pos2::new(lead_r.right() - 70.0, row), knob(&params.lead_volume, setter, 60.0, EMBER).label("VOLUME"));

    for (i, p) in [&params.bass, &params.mid, &params.treble, &params.presence].into_iter().enumerate() {
        let k = knob(p, setter, 50.0, PAL.accent).bipolar(true);
        put_knob(ui, Pos2::new(tone.left() + 54.0 + 88.0 * i as f32, row), k);
    }

    put_knob(ui, Pos2::new(master.left() + 56.0, row - 10.0), knob(&params.reverb, setter, 50.0, PAL.accent2));
    let boost_mode = params.fs_boost.value();
    let master_label = if boost_mode { "BOOST" } else { "MASTER" };
    put_knob(
        ui,
        Pos2::new(master.right() - 60.0, row - 10.0),
        knob(&params.master, setter, 58.0, PAL.accent).label(master_label),
    );
    let fsb = Selector::new(&params.fs_boost, setter, &["MASTER", "FS BOOST"], &PAL).size(Vec2::new(200.0, 26.0));
    rage_ui::place(ui, Pos2::new(master.center().x, bottom - 26.0), fsb.get_size(), fsb);

    // ---- Row 2: graphic EQ, footswitch, rear panel ----
    let top2 = bottom + 12.0;
    let bottom2 = top2 + 234.0;
    let geq = Rect::from_min_max(Pos2::new(inner.left(), top2), Pos2::new(inner.left() + 610.0, bottom2));
    let fsw = Rect::from_min_max(Pos2::new(geq.right() + 10.0, top2), Pos2::new(geq.right() + 230.0, bottom2));
    let rear = Rect::from_min_max(Pos2::new(fsw.right() + 10.0, top2), Pos2::new(inner.right(), bottom2));
    for r in [geq, fsw, rear] {
        luxe::recess(&painter, r, &PAL);
    }
    let eq_lead = params.eq_on_lead.value();
    let eq_col = if eq_lead { EMBER } else { ICE };
    section(&painter, geq, "GRAPHIC EQ", eq_col);
    section(&painter, fsw, "FOOTSWITCH", PAL.accent);
    section(&painter, rear, "REAR PANEL", PAL.accent);

    let fpal = Palette { accent: eq_col, ..PAL };
    let labels = ["80", "240", "750", "2.2K", "6.6K"];
    for (i, p) in params.geq().into_iter().enumerate() {
        let f = Fader::new(p, setter, labels[i], &fpal).size(Vec2::new(46.0, 196.0));
        rage_ui::place(ui, Pos2::new(geq.left() + 44.0 + 56.0 * i as f32, geq.center().y + 12.0), f.get_size(), f);
    }
    let scr = Rect::from_min_max(
        Pos2::new(geq.left() + 316.0, geq.top() + 34.0),
        Pos2::new(geq.right() - 16.0, geq.bottom() - 58.0),
    );
    let area = luxe::screen(&painter, scr, &fpal);
    draw_curves(&painter, area, params, eq_col);
    luxe::glass(&painter, scr);
    luxe::engraved(
        &painter,
        Pos2::new(scr.left(), geq.bottom() - 30.0),
        Align2::LEFT_CENTER,
        "ASSIGN",
        10.0,
        PAL.muted,
        2.0,
    );
    let asg = Selector::new(&params.eq_on_lead, setter, &["RHYTHM", "LEAD"], &fpal).size(Vec2::new(170.0, 26.0));
    rage_ui::place(ui, Pos2::new(scr.right() - 85.0, geq.bottom() - 30.0), asg.get_size(), asg);

    // Footswitch: the three functions as latching LED buttons, like the pedal's LEDs.
    let fs_col = [EMBER, PAL.accent2, Color32::from_rgb(255, 84, 84)];
    let bm = if boost_mode { "BOOST" } else { "MUTE" };
    let b1 = LedButton::new(&params.lead, setter, "LEAD", &PAL).color(fs_col[0]).size(Vec2::new(180.0, 34.0));
    let b2 = LedButton::new(&params.reverb_on, setter, "REVERB", &PAL).color(fs_col[1]).size(Vec2::new(180.0, 34.0));
    let b3 = LedButton::new(&params.boost_mute, setter, bm, &PAL).color(fs_col[2]).size(Vec2::new(180.0, 34.0));
    let x = fsw.center().x;
    rage_ui::place(ui, Pos2::new(x, fsw.top() + 64.0), b1.get_size(), b1);
    rage_ui::place(ui, Pos2::new(x, fsw.top() + 112.0), b2.get_size(), b2);
    rage_ui::place(ui, Pos2::new(x, fsw.top() + 160.0), b3.get_size(), b3);
    luxe::engraved(
        &painter,
        Pos2::new(x, fsw.bottom() - 22.0),
        Align2::CENTER_CENTER,
        "MAP TO MIDI IN YOUR DAW",
        9.0,
        alpha(PAL.muted, 0.7),
        1.5,
    );

    let rows = [("OUTPUT POWER", 0), ("POWER TUBES", 1), ("SPEAKER LOAD", 2)];
    for (label, i) in rows {
        let y = rear.top() + 56.0 + 62.0 * i as f32;
        luxe::engraved(
            &painter,
            Pos2::new(rear.left() + 18.0, y - 18.0),
            Align2::LEFT_CENTER,
            label,
            10.0,
            PAL.muted,
            2.0,
        );
        let size = Vec2::new(rear.width() - 36.0, 28.0);
        let c = Pos2::new(rear.center().x, y + 6.0);
        match i {
            0 => {
                let s = Selector::new(&params.power, setter, &["100 W", "50 W", "25 W"], &PAL).size(size);
                rage_ui::place(ui, c, size, s);
            }
            1 => {
                let s = Selector::new(&params.tubes, setter, &["6L6", "EL34"], &PAL).size(size);
                rage_ui::place(ui, c, size, s);
            }
            _ => {
                let s = Selector::new(&params.load, setter, &["4 Ω", "8 Ω", "16 Ω"], &PAL).size(size);
                rage_ui::place(ui, c, size, s);
            }
        }
    }

    // ---- Cab ----
    let rack = Rect::from_min_max(Pos2::new(inner.left(), bottom2 + 12.0), Pos2::new(inner.right(), inner.bottom()));
    let rm = RackMeters { input: meters.input.load(Ordering::Relaxed), output: out, gate: None };
    cab_rack::draw(ui, rack, &PAL, loader, &params.cab, &params.output, setter, rm);
}

fn section(painter: &egui::Painter, r: Rect, text: &str, col: Color32) {
    luxe::section(painter, r.left_top() + Vec2::new(16.0, 18.0), text, &Palette { accent: col, ..PAL });
}

/// Soft coloured backlight on the active channel's recess.
fn channel_glow(painter: &egui::Painter, r: Rect, col: Color32, on: bool) {
    if on {
        rage_ui::paint::radial_glow(painter, r.center(), r.size() * 0.55, col, 0.07);
        painter.rect_stroke(r, 12.0, Stroke::new(1.0_f32, alpha(col, 0.35)), egui::StrokeKind::Inside);
    }
}

/// Big red pilot jewel.
fn jewel(painter: &egui::Painter, c: Pos2, level: f32) {
    let red = Color32::from_rgb(255, 60, 50);
    rage_ui::paint::radial_glow(painter, c, Vec2::splat(28.0), red, 0.5 * level);
    painter.circle_filled(c, 10.0, Color32::from_rgb(20, 18, 20));
    painter.circle_stroke(c, 10.0, Stroke::new(1.5_f32, alpha(luxe::GOLD, 0.6)));
    painter.circle_filled(c, 7.5, theme::mix(Color32::from_rgb(70, 12, 12), red, level));
    painter.circle_filled(c + Vec2::new(-2.5, -2.5), 2.2, alpha(Color32::WHITE, 0.2 + 0.5 * level));
}

/// Response screen: graphic EQ (bright) over the active tone controls (dim).
fn draw_curves(painter: &egui::Painter, area: Rect, params: &XHundredParams, col: Color32) {
    let (lo, hi, range) = (40.0, 16000.0, GEQ_RANGE_DB + 2.0);
    luxe::freq_grid(painter, area, lo, hi, range, &PAL);
    let c = params.controls();
    let sr = 48000.0;
    let tone = amp::tone_filters(&c, sr);
    let geq = amp::geq_filters(&c, sr);
    let y = |db: f32| area.center().y - db / range * area.height() / 2.0;
    let n = 160;
    let mut tone_pts = Vec::with_capacity(n);
    let mut geq_pts = Vec::with_capacity(n);
    for i in 0..n {
        let x = area.left() + area.width() * i as f32 / (n - 1) as f32;
        let f = luxe::x_to_freq(area, x, lo, hi);
        let t: f32 = tone.iter().map(|b| b.magnitude_db(f, sr)).sum();
        let g: f32 = geq.iter().map(|b| b.magnitude_db(f, sr)).sum();
        tone_pts.push(Pos2::new(x, y(t.clamp(-range, range))));
        geq_pts.push(Pos2::new(x, y(g.clamp(-range, range))));
    }
    painter.add(egui::Shape::line(tone_pts, Stroke::new(1.5_f32, alpha(PAL.muted, 0.55))));
    luxe::fill_under(painter, &geq_pts, area.center().y, col, 0.12);
    luxe::glow_line(painter, geq_pts, col, 2.0);
    for (i, &f) in GEQ_FREQS.iter().enumerate() {
        let x = luxe::freq_to_x(area, f, lo, hi);
        painter.circle_filled(
            Pos2::new(x, y(geq[i].magnitude_db(f, sr).clamp(-range, range))),
            3.0,
            theme::mix(col, Color32::WHITE, 0.4),
        );
    }
}
