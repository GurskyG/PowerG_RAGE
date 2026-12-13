//! Quadrant UI (Luxe series): four console-style slot strips (IR display, load and browse
//! buttons, five machined knobs and a polarity switch), and a master section with a live stereo
//! "stage" showing where each cab sits, output level, meters and power.

use crate::{Meters, QuadrantParams, SlotParams, MAX_DELAY_MS, SLOTS};
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui};
use rage_dsp::cab::CabLoader;
use rage_ui::cab_rack;
use rage_ui::egui::{Align2, Color32, Pos2, Rect, Stroke, Vec2};
use rage_ui::luxe::{self, LedButton};
use rage_ui::modern::{self, Palette, PowerButton, RingKnob};
use rage_ui::paint;
use rage_ui::theme::{self, alpha};
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub const WIDTH: u32 = 1100;
pub const HEIGHT: u32 = 664;

/// One colour per slot.
pub const SLOT_COLORS: [Color32; SLOTS] = [
    Color32::from_rgb(226, 188, 116),
    Color32::from_rgb(140, 205, 255),
    Color32::from_rgb(240, 134, 156),
    Color32::from_rgb(112, 218, 172),
];

pub fn create(
    params: Arc<QuadrantParams>,
    meters: Arc<Meters>,
    loaders: [Arc<CabLoader>; SLOTS],
) -> Option<Box<dyn Editor>> {
    create_egui_editor(
        params.editor_state.clone(),
        (),
        |ctx, _| theme::install(ctx),
        move |ctx, setter, _| {
            for (i, l) in loaders.iter().enumerate() {
                cab_rack::sync_ir_path(params.ir_path(i), l);
            }
            rage_ui::canvas(ctx, |ui| draw(ui, &params, setter, &meters, &loaders));
            ctx.request_repaint();
        },
    )
}

fn draw(
    ui: &mut egui::Ui,
    params: &QuadrantParams,
    setter: &ParamSetter,
    meters: &Meters,
    loaders: &[Arc<CabLoader>; SLOTS],
) {
    let pal = luxe::LUXE;
    let painter = ui.painter().clone();
    let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH as f32, HEIGHT as f32));
    luxe::faceplate(&painter, full, &pal, 53);
    luxe::nameplate(
        &painter,
        Pos2::new(WIDTH as f32 / 2.0, 62.0),
        "QUADRANT",
        "FOUR-SLOT STEREO IMPULSE RESPONSE LOADER",
        &pal,
    );

    for (i, (sp, loader)) in params.slots.iter().zip(loaders).enumerate() {
        let r = Rect::from_min_size(Pos2::new(50.0, 106.0 + i as f32 * 126.0), Vec2::new(800.0, 116.0));
        slot_strip(ui, &painter, r, i, sp, setter, meters.slot[i].load(Ordering::Relaxed), loader, &pal);
    }

    // ---- Master ----
    let m = Rect::from_min_max(Pos2::new(866.0, 106.0), Pos2::new(WIDTH as f32 - 50.0, 106.0 + 3.0 * 126.0 + 116.0));
    luxe::recess(&painter, m, &pal);
    luxe::section(&painter, m.left_top() + Vec2::new(16.0, 18.0), "STAGE", &pal);
    let stage = Rect::from_min_max(m.left_top() + Vec2::new(14.0, 36.0), Pos2::new(m.right() - 14.0, m.top() + 214.0));
    let area = luxe::screen(&painter, stage, &pal);
    draw_stage(&painter, area, params, meters, &pal);
    luxe::glass(&painter, stage);

    luxe::section(&painter, Pos2::new(m.left() + 16.0, m.top() + 246.0), "MASTER", &pal);
    let k = RingKnob::new(&params.output, setter, &pal).diameter(46.0).knurl(true).ticks(11).bipolar(true);
    rage_ui::place(ui, Pos2::new(m.left() + 66.0, m.top() + 318.0), k.size(), k);
    let (l, r) = (meters.out_l.load(Ordering::Relaxed), meters.out_r.load(Ordering::Relaxed));
    let mx = m.right() - 54.0;
    for (j, v) in [l, r].into_iter().enumerate() {
        let rect = Rect::from_min_size(Pos2::new(mx + j as f32 * 18.0, m.top() + 262.0), Vec2::new(12.0, 110.0));
        luxe::meter_v(&painter, rect, v, &pal);
        painter.text(
            rect.center_bottom() + Vec2::new(0.0, 10.0),
            Align2::CENTER_CENTER,
            ["L", "R"][j],
            theme::label(10.0),
            pal.muted,
        );
    }
    let pb = PowerButton::new(&params.bypass, setter, &pal).diameter(48.0).pulse((l.max(r) * 2.0).min(1.0));
    rage_ui::place(ui, Pos2::new(m.center().x, m.bottom() - 58.0), pb.size(), pb);

    luxe::engraved(
        &painter,
        Pos2::new(WIDTH as f32 / 2.0, HEIGHT as f32 - 34.0),
        Align2::CENTER_CENTER,
        "POWERG  ·  LUXE SERIES  ·  MODEL QD-4",
        9.5,
        alpha(pal.muted, 0.7),
        2.5,
    );
}

#[allow(clippy::too_many_arguments)]
fn slot_strip(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    r: Rect,
    i: usize,
    p: &SlotParams,
    setter: &ParamSetter,
    level: f32,
    loader: &Arc<CabLoader>,
    pal: &Palette,
) {
    let color = SLOT_COLORS[i];
    let on = p.on.value();
    luxe::recess(painter, r, pal);
    // Colour tab on the left edge.
    painter.rect_filled(
        Rect::from_min_size(r.left_top() + Vec2::new(0.0, 16.0), Vec2::new(3.0, r.height() - 32.0)),
        1.5,
        if on { color } else { alpha(color, 0.25) },
    );

    // Slot number and on switch.
    let nx = r.left() + 42.0;
    if on {
        paint::radial_glow(
            painter,
            Pos2::new(nx, r.top() + 40.0),
            Vec2::splat(26.0),
            color,
            0.10 + 0.4 * (level * 3.0).min(1.0),
        );
    }
    painter.text(
        Pos2::new(nx, r.top() + 40.0),
        Align2::CENTER_CENTER,
        (i + 1).to_string(),
        theme::label(34.0),
        if on { color } else { alpha(color, 0.35) },
    );
    let b = LedButton::new(&p.on, setter, "ON", pal).size(Vec2::new(58.0, 24.0)).color(color);
    rage_ui::place(ui, Pos2::new(nx, r.bottom() - 24.0), b.get_size(), b);

    // IR display.
    let scr =
        Rect::from_min_max(Pos2::new(r.left() + 86.0, r.top() + 14.0), Pos2::new(r.left() + 340.0, r.bottom() - 14.0));
    let area = luxe::screen(painter, scr, &Palette { accent: color, ..*pal });
    let st = loader.status();
    luxe::spaced_text(
        painter,
        area.left_top() + Vec2::new(4.0, 2.0),
        Align2::LEFT_TOP,
        "IMPULSE RESPONSE",
        theme::label(9.5),
        alpha(pal.muted, 0.8),
        1.8,
    );
    let mut name = st.name.clone();
    if name.chars().count() > 22 {
        name = name.chars().take(21).collect::<String>() + "…";
    }
    painter.text(
        Pos2::new(area.left() + 4.0, area.center().y + 1.0),
        Align2::LEFT_CENTER,
        name,
        theme::label(19.0),
        if on { pal.text } else { alpha(pal.text, 0.45) },
    );
    let (line, col) = if st.loading {
        ("Loading…".to_string(), color)
    } else if let Some(e) = &st.error {
        (e.clone(), Color32::from_rgb(255, 110, 100))
    } else {
        let src = if st.path.is_empty() { "Built-in voicing" } else { "WAV" };
        (format!("{src}  ·  {:.1} kHz", loader.sample_rate() / 1000.0), alpha(pal.muted, 0.9))
    };
    painter.text(area.left_bottom() + Vec2::new(4.0, -2.0), Align2::LEFT_BOTTOM, line, theme::label(10.5), col);
    // Activity meter along the right edge of the display.
    let mr = Rect::from_min_max(
        Pos2::new(area.right() - 6.0, area.top() + 4.0),
        Pos2::new(area.right() - 2.0, area.bottom() - 4.0),
    );
    painter.rect_filled(mr, 2.0, alpha(Color32::BLACK, 0.5));
    let norm = ((rage_dsp::gain_to_db(level) + 48.0) / 48.0).clamp(0.0, 1.0);
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(mr.left(), mr.bottom() - mr.height() * norm), mr.right_bottom()),
        2.0,
        color,
    );
    luxe::glass(painter, scr);

    // Load / browse.
    let bx = scr.right() + 12.0;
    if modern::button(ui, Rect::from_min_size(Pos2::new(bx, r.top() + 14.0), Vec2::new(68.0, 26.0)), "LOAD…", pal)
        .clicked()
    {
        cab_rack::pick_ir(loader.clone());
    }
    if modern::button(ui, Rect::from_min_size(Pos2::new(bx, r.top() + 45.0), Vec2::new(32.0, 26.0)), "‹", pal).clicked()
    {
        loader.step(-1);
    }
    if modern::button(ui, Rect::from_min_size(Pos2::new(bx + 36.0, r.top() + 45.0), Vec2::new(32.0, 26.0)), "›", pal)
        .clicked()
    {
        loader.step(1);
    }
    if modern::button(ui, Rect::from_min_size(Pos2::new(bx, r.top() + 76.0), Vec2::new(68.0, 26.0)), "BUILT-IN", pal)
        .clicked()
    {
        loader.load(Default::default());
    }

    // Knobs.
    let kp = Palette { accent: color, ..*pal };
    let ks: [(&FloatParam, &str, bool); 5] = [
        (&p.level, "LEVEL", false),
        (&p.pan, "PAN", true),
        (&p.delay, "DELAY", false),
        (&p.low_cut, "LOW CUT", false),
        (&p.high_cut, "HIGH CUT", false),
    ];
    let kx0 = bx + 106.0;
    for (j, (param, label, bip)) in ks.into_iter().enumerate() {
        let k = RingKnob::new(param, setter, &kp).diameter(32.0).knurl(true).ticks(11).bipolar(bip).label(label);
        rage_ui::place(ui, Pos2::new(kx0 + j as f32 * 64.0, r.center().y + 2.0), k.size(), k);
    }
    let b = LedButton::new(&p.invert, setter, "Ø", pal).size(Vec2::new(46.0, 26.0)).color(color);
    rage_ui::place(ui, Pos2::new(r.right() - 34.0, r.center().y), b.get_size(), b);
    painter.text(
        Pos2::new(r.right() - 34.0, r.center().y + 26.0),
        Align2::CENTER_CENTER,
        "PHASE",
        theme::label(10.0),
        pal.muted,
    );
}

/// Bird's-eye stereo stage: left to right is pan, distance from the front is the slot delay, dot
/// size is level, and dots glow with the signal.
fn draw_stage(painter: &egui::Painter, area: Rect, params: &QuadrantParams, meters: &Meters, pal: &Palette) {
    let front = area.bottom() - 12.0;
    let back = area.top() + 16.0;
    let cx = area.center().x;
    // Perspective guide lines.
    for k in 0..=4 {
        let t = k as f32 / 4.0;
        let y = front + (back - front) * t;
        let half = area.width() * 0.5 * (1.0 - 0.35 * t) - 6.0;
        painter.line_segment(
            [Pos2::new(cx - half, y), Pos2::new(cx + half, y)],
            Stroke::new(1.0_f32, alpha(pal.muted, 0.08 + 0.04 * (1.0 - t))),
        );
    }
    for k in -2..=2 {
        let x = k as f32 / 2.0;
        painter.line_segment(
            [
                Pos2::new(cx + x * (area.width() * 0.5 - 6.0), front),
                Pos2::new(cx + x * (area.width() * 0.5 * 0.65 - 6.0), back),
            ],
            Stroke::new(1.0_f32, alpha(pal.muted, if k == 0 { 0.16 } else { 0.07 })),
        );
    }
    painter.text(
        Pos2::new(area.left() + 4.0, front + 4.0),
        Align2::LEFT_TOP,
        "L",
        theme::label(9.5),
        alpha(pal.muted, 0.8),
    );
    painter.text(
        Pos2::new(area.right() - 4.0, front + 4.0),
        Align2::RIGHT_TOP,
        "R",
        theme::label(9.5),
        alpha(pal.muted, 0.8),
    );
    painter.text(Pos2::new(cx, back - 10.0), Align2::CENTER_CENTER, "35 ms", theme::label(9.0), alpha(pal.muted, 0.6));

    for (i, s) in params.slots.iter().enumerate() {
        if !s.on.value() {
            continue;
        }
        let t = s.delay.value() / MAX_DELAY_MS;
        let y = front + (back - front) * t;
        let half = area.width() * 0.5 * (1.0 - 0.35 * t) - 14.0;
        let pos = Pos2::new(cx + s.pan.value() / 100.0 * half, y);
        let lvl = meters.slot[i].load(Ordering::Relaxed);
        let size = 4.0 + 4.0 * ((s.level.value() + 36.0) / 42.0).clamp(0.0, 1.0);
        paint::radial_glow(painter, pos, Vec2::splat(size * 3.0), SLOT_COLORS[i], 0.25 + 0.5 * (lvl * 3.0).min(1.0));
        painter.circle_filled(pos, size, SLOT_COLORS[i]);
        painter.text(pos, Align2::CENTER_CENTER, (i + 1).to_string(), theme::label(9.5), Color32::from_rgb(16, 16, 18));
    }
}
