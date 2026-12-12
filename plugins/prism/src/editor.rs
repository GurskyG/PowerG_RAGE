//! Prism UI (Luxe series): a large glass display with the live spectrum, each band's curve in its
//! own jewel tone, the summed EQ curve in gold and draggable band nodes; underneath, five band
//! strips of machined knobs and an output section.

use crate::{set_band, Kind, PrismParams, Shared, BANDS, LAYOUT};
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui};
use rage_dsp::Biquad;
use rage_ui::egui::{Align2, Color32, Pos2, Rect, Stroke, Vec2};
use rage_ui::luxe::{self, Analyzer, XyNode};
use rage_ui::modern::{Palette, PowerButton, RingKnob};
use rage_ui::theme::{self, alpha};
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub const WIDTH: u32 = 900;
pub const HEIGHT: u32 = 570;

/// One jewel tone per band, low to high.
pub const BAND_COLORS: [Color32; BANDS] = [
    Color32::from_rgb(242, 98, 110),
    Color32::from_rgb(246, 168, 74),
    Color32::from_rgb(196, 222, 104),
    Color32::from_rgb(92, 212, 200),
    Color32::from_rgb(130, 150, 255),
];

const LO: f32 = 20.0;
const HI: f32 = 20000.0;
const RANGE_DB: f32 = 18.0;

pub fn create(params: Arc<PrismParams>, shared: Arc<Shared>) -> Option<Box<dyn Editor>> {
    create_egui_editor(
        params.editor_state.clone(),
        Analyzer::new(4096),
        |ctx, _| theme::install(ctx),
        move |ctx, setter, analyzer| {
            analyzer.update(&shared.tap);
            let sr = shared.sample_rate.load(Ordering::Relaxed);
            rage_ui::canvas(ctx, |ui| draw(ui, &params, setter, analyzer, sr));
            ctx.request_repaint();
        },
    )
}

fn draw(ui: &mut egui::Ui, params: &PrismParams, setter: &ParamSetter, analyzer: &Analyzer, sr: f32) {
    let pal = luxe::LUXE;
    let painter = ui.painter().clone();
    let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH as f32, HEIGHT as f32));
    luxe::faceplate(&painter, full, &pal, 37);
    luxe::nameplate(&painter, Pos2::new(WIDTH as f32 / 2.0, 62.0), "PRISM", "5-BAND PARAMETRIC EQUALIZER", &pal);

    // ---- Graph ----
    let scr = Rect::from_min_max(Pos2::new(50.0, 106.0), Pos2::new(WIDTH as f32 - 50.0, 306.0));
    let area = luxe::screen(&painter, scr, &pal);
    let clip = painter.with_clip_rect(area);
    luxe::freq_grid(&clip, area, LO, HI, RANGE_DB, &pal);
    analyzer.draw(&clip, area, sr, LO, HI, -90.0, alpha(pal.muted, 0.9));

    let y_of = |db: f32| area.center().y - db / RANGE_DB * area.height() * 0.5;
    let mut filters = [Biquad::default(); BANDS];
    for (i, f) in filters.iter_mut().enumerate() {
        let (g, fr, q) = params.band(i);
        set_band(f, i, g.value(), fr.value(), q.map_or(0.71, |q| q.value()), sr);
    }
    let cols = 360;
    let xs: Vec<f32> = (0..=cols).map(|i| area.left() + area.width() * i as f32 / cols as f32).collect();
    let mut total = vec![0.0f32; xs.len()];
    for (i, f) in filters.iter().enumerate() {
        let gain = params.band(i).0.value();
        if gain.abs() < 0.05 {
            continue;
        }
        let pts: Vec<Pos2> = xs
            .iter()
            .zip(total.iter_mut())
            .map(|(&x, t)| {
                let db = f.magnitude_db(luxe::x_to_freq(area, x, LO, HI), sr);
                *t += db;
                Pos2::new(x, y_of(db))
            })
            .collect();
        // Fill between the band's curve and 0 dB.
        let zero = y_of(0.0);
        let mut mesh = egui::epaint::Mesh::default();
        for p in &pts {
            mesh.colored_vertex(*p, alpha(BAND_COLORS[i], 0.16));
            mesh.colored_vertex(Pos2::new(p.x, zero), alpha(BAND_COLORS[i], 0.02));
        }
        for k in 0..(pts.len() as u32 - 1) {
            mesh.add_triangle(2 * k, 2 * k + 1, 2 * k + 2);
            mesh.add_triangle(2 * k + 1, 2 * k + 3, 2 * k + 2);
        }
        clip.add(egui::Shape::mesh(mesh));
        clip.add(egui::Shape::line(pts, Stroke::new(1.0_f32, alpha(BAND_COLORS[i], 0.6))));
    }
    let out_db = params.output.value();
    let sum: Vec<Pos2> = xs.iter().zip(&total).map(|(&x, &t)| Pos2::new(x, y_of(t + out_db))).collect();
    luxe::glow_line(&clip, sum, luxe::GOLD_LIGHT, 2.0);

    // Draggable nodes.
    let to_screen = |f: f32, g: f32| Pos2::new(luxe::freq_to_x(area, f, LO, HI), y_of(g));
    let from_screen =
        |p: Pos2| (luxe::x_to_freq(area, p.x, LO, HI), (area.center().y - p.y) / (area.height() * 0.5) * RANGE_DB);
    for i in 0..BANDS {
        let (g, f, _) = params.band(i);
        let lab = (i + 1).to_string();
        let bounds = Rect::from_min_max(
            Pos2::new(luxe::freq_to_x(area, LAYOUT[i].2, LO, HI), area.top() + 8.0),
            Pos2::new(luxe::freq_to_x(area, LAYOUT[i].3, LO, HI), area.bottom() - 8.0),
        );
        XyNode {
            x: f,
            y: g,
            setter,
            color: BAND_COLORS[i],
            label: &lab,
            to_screen: &to_screen,
            from_screen: &from_screen,
        }
        .show(ui, bounds);
    }
    luxe::spaced_text(
        &painter,
        area.right_top() + Vec2::new(-8.0, 6.0),
        Align2::RIGHT_TOP,
        "ANALYSER",
        theme::label(10.0),
        alpha(pal.muted, 0.8),
        2.0,
    );
    luxe::glass(&painter, scr);

    // ---- Band strips ----
    let bank = Rect::from_min_max(Pos2::new(50.0, 320.0), Pos2::new(WIDTH as f32 - 160.0, 524.0));
    luxe::recess(&painter, bank, &pal);
    let col_w = bank.width() / BANDS as f32;
    for i in 0..BANDS {
        let x0 = bank.left() + col_w * i as f32;
        let cx = x0 + col_w / 2.0;
        let color = BAND_COLORS[i];
        if i > 0 {
            painter.line_segment(
                [Pos2::new(x0, bank.top() + 14.0), Pos2::new(x0, bank.bottom() - 14.0)],
                Stroke::new(1.0_f32, alpha(pal.muted, 0.12)),
            );
        }
        luxe::diamond(&painter, Pos2::new(cx - 34.0, bank.top() + 18.0), 3.2, color);
        luxe::spaced_text(
            &painter,
            Pos2::new(cx - 26.0, bank.top() + 18.0),
            Align2::LEFT_CENTER,
            &LAYOUT[i].1.to_uppercase(),
            theme::label(11.0),
            alpha(pal.text, 0.85),
            1.8,
        );
        let (g, f, q) = params.band(i);
        let k = RingKnob::new(g, setter, &pal)
            .diameter(36.0)
            .knurl(true)
            .ticks(11)
            .bipolar(true)
            .accent(color)
            .label("GAIN");
        rage_ui::place(ui, Pos2::new(cx - 34.0, bank.top() + 82.0), k.size(), k);
        let k = RingKnob::new(f, setter, &pal).diameter(36.0).knurl(true).ticks(11).accent(color).label("FREQ");
        rage_ui::place(ui, Pos2::new(cx + 34.0, bank.top() + 82.0), k.size(), k);
        match q {
            Some(q) => {
                let k = RingKnob::new(q, setter, &pal).diameter(28.0).knurl(true).accent(color).label("Q");
                rage_ui::place(ui, Pos2::new(cx, bank.top() + 162.0), k.size(), k);
            }
            None => shelf_icon(&painter, Pos2::new(cx, bank.top() + 160.0), LAYOUT[i].0, color, &pal),
        }
    }

    // ---- Output ----
    let side = Rect::from_min_max(Pos2::new(WIDTH as f32 - 146.0, 320.0), Pos2::new(WIDTH as f32 - 50.0, 524.0));
    luxe::recess(&painter, side, &pal);
    luxe::section(&painter, side.left_top() + Vec2::new(14.0, 18.0), "OUT", &pal);
    let k =
        RingKnob::new(&params.output, setter, &pal).diameter(40.0).knurl(true).ticks(11).bipolar(true).label("LEVEL");
    rage_ui::place(ui, Pos2::new(side.center().x, side.top() + 84.0), k.size(), k);
    let pb = PowerButton::new(&params.bypass, setter, &pal).diameter(40.0);
    rage_ui::place(ui, Pos2::new(side.center().x, side.bottom() - 46.0), pb.size(), pb);

    luxe::engraved(
        &painter,
        Pos2::new(WIDTH as f32 / 2.0, HEIGHT as f32 - 34.0),
        Align2::CENTER_CENTER,
        "POWERG  ·  LUXE SERIES  ·  MODEL PQ-5",
        9.5,
        alpha(pal.muted, 0.7),
        2.5,
    );
}

/// Small glyph of a shelf response, shown where peaking bands have their Q knob.
fn shelf_icon(painter: &egui::Painter, c: Pos2, kind: Kind, color: Color32, pal: &Palette) {
    let w = 46.0;
    let h = 12.0;
    let pts: Vec<Pos2> = (0..=40)
        .map(|i| {
            let t = i as f32 / 40.0;
            let s = 1.0 / (1.0 + (-(t - 0.5) * 12.0).exp());
            let v = if kind == Kind::LowShelf { 1.0 - s } else { s };
            Pos2::new(c.x - w / 2.0 + w * t, c.y + h / 2.0 - v * h)
        })
        .collect();
    luxe::glow_line(painter, pts, alpha(color, 0.8), 1.4);
    let txt = if kind == Kind::LowShelf { "LOW SHELF" } else { "HIGH SHELF" };
    painter.text(c + Vec2::new(0.0, 22.0), Align2::CENTER_CENTER, txt, theme::label(10.5), pal.muted);
}
