//! X-Hundred UI: the 2x12 combo itself. The front shows the control panel laid out as on the
//! hardware (labels from the owner's manual and schematic) above the grille; the rear shows the
//! rear-panel switches, the footswitch and the cab IR loader. Toggle with the tab under the grille.

use crate::amp::GEQ_LABELS;
use crate::{Meters, XHundredParams, BUILT_IN_CAB};
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui};
use rage_dsp::cab::CabLoader;
use rage_ui::cab_rack::{self, RackMeters};
use rage_ui::combo::{self, EqSlider, FootButton, MiniToggle, SkirtKnob, OUTLINE, SILK};
use rage_ui::egui::{Align2, Color32, Id, Pos2, Rect, Sense, Stroke, Vec2};
use rage_ui::modern::Palette;
use rage_ui::paint;
use rage_ui::theme::{self, alpha};
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub const WIDTH: u32 = 1280;
pub const HEIGHT: u32 = 900;

/// Palette for the shared cab unit on the rear view: black and silver with red LEDs.
const RACK: Palette = Palette {
    bg_top: Color32::from_rgb(20, 20, 22),
    bg_bottom: Color32::from_rgb(8, 8, 9),
    card_top: Color32::from_rgb(30, 30, 33),
    card_bottom: Color32::from_rgb(16, 16, 18),
    border: Color32::from_rgba_premultiplied(18, 18, 18, 18),
    text: Color32::from_rgb(236, 234, 228),
    muted: Color32::from_rgb(140, 140, 146),
    accent: Color32::from_rgb(255, 56, 44),
    accent2: Color32::from_rgb(255, 150, 120),
    cap: Color32::from_rgb(40, 40, 44),
};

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

/// Front-panel x positions, scaled from the photo of the panel.
mod x {
    pub const INPUT: f32 = 150.0;
    pub const BOX1: (f32, f32) = (188.0, 470.0);
    pub const RHYTHM: f32 = 224.0;
    pub const DRIVE: f32 = 293.0;
    pub const LEAD: f32 = 362.0;
    pub const MASTER: f32 = 431.0;
    pub const BOX2: (f32, f32) = (478.0, 690.0);
    pub const BASS: f32 = 514.0;
    pub const MID: f32 = 584.0;
    pub const TREBLE: f32 = 654.0;
    pub const BOX3: (f32, f32) = (698.0, 770.0);
    pub const PRESENCE: f32 = 734.0;
    pub const BOX4: (f32, f32) = (778.0, 850.0);
    pub const REVERB: f32 = 814.0;
    pub const BOX5: (f32, f32) = (858.0, 1068.0);
    pub const EQ0: f32 = 900.0;
    pub const EQ_STEP: f32 = 29.0;
    pub const EQ_ASSIGN: f32 = 1046.0;
    pub const OPERATE: f32 = 1104.0;
    pub const POWER: f32 = 1144.0;
}

fn draw(ui: &mut egui::Ui, params: &XHundredParams, setter: &ParamSetter, meters: &Meters, loader: &Arc<CabLoader>) {
    let painter = ui.painter().clone();
    let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH as f32, HEIGHT as f32));
    let rear_id = Id::new("x-hundred-rear-view");
    let rear = ui.ctx().data(|d| d.get_temp::<bool>(rear_id)).unwrap_or(false);

    // Studio backdrop.
    paint::gradient_rect(&painter, full, Color32::from_rgb(132, 132, 134), Color32::from_rgb(88, 88, 90));
    paint::radial_glow(&painter, Pos2::new(full.center().x, 380.0), Vec2::new(760.0, 520.0), Color32::WHITE, 0.10);

    // Cabinet: top surface, front, handle, corners.
    let body = Rect::from_min_max(Pos2::new(34.0, 96.0), Pos2::new(WIDTH as f32 - 34.0, HEIGHT as f32 - 16.0));
    painter.rect_filled(body.translate(Vec2::new(0.0, 10.0)).expand(4.0), 24.0, alpha(Color32::BLACK, 0.35));
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(body.left() + 30.0, 62.0),
            Pos2::new(body.right() - 30.0, 62.0),
            Pos2::new(body.right() - 4.0, body.top() + 8.0),
            Pos2::new(body.left() + 4.0, body.top() + 8.0),
        ],
        Color32::from_rgb(30, 30, 32),
        Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.08)),
    ));
    combo::tolex(ui, &painter, body, 20.0, Color32::WHITE);
    painter.rect_stroke(body, 20.0, Stroke::new(1.5_f32, alpha(Color32::WHITE, 0.10)), egui::StrokeKind::Inside);
    combo::handle(
        &painter,
        Rect::from_min_max(Pos2::new(full.center().x - 150.0, 16.0), Pos2::new(full.center().x + 150.0, 74.0)),
    );
    combo::corner(&painter, Pos2::new(body.left() + 30.0, 64.0), false);
    combo::corner(&painter, Pos2::new(body.right() - 30.0, 64.0), true);

    let panel = Rect::from_min_max(Pos2::new(112.0, 114.0), Pos2::new(WIDTH as f32 - 112.0, 292.0));
    let grille = Rect::from_min_max(Pos2::new(78.0, 322.0), Pos2::new(WIDTH as f32 - 78.0, HEIGHT as f32 - 62.0));

    if rear {
        draw_rear(ui, params, setter, meters, loader, panel, grille);
    } else {
        draw_front(ui, params, setter, meters, panel, grille);
    }

    // View tab on the bottom strip.
    let tab = Rect::from_center_size(Pos2::new(full.center().x, HEIGHT as f32 - 39.0), Vec2::new(340.0, 26.0));
    let resp = ui.interact(tab, Id::new("x-hundred-view-tab"), Sense::click());
    if resp.clicked() {
        ui.ctx().data_mut(|d| d.insert_temp(rear_id, !rear));
    }
    let hot = resp.hovered();
    painter.rect_filled(tab, 13.0, alpha(Color32::BLACK, if hot { 0.55 } else { 0.35 }));
    painter.rect_stroke(
        tab,
        13.0,
        Stroke::new(1.0_f32, alpha(SILK, if hot { 0.5 } else { 0.2 })),
        egui::StrokeKind::Inside,
    );
    let ir = if params.cab.value() { short(&loader.status().name, 24) } else { "IR OFF (STANDBY)".into() };
    let text = if rear { "<  FRONT PANEL".to_string() } else { format!("REAR PANEL & IR  >   {ir}") };
    painter.text(
        tab.center(),
        Align2::CENTER_CENTER,
        text,
        theme::label(12.0),
        alpha(SILK, if hot { 1.0 } else { 0.75 }),
    );
}

fn short(s: &str, n: usize) -> String {
    if s.chars().count() > n {
        s.chars().take(n - 1).collect::<String>() + "…"
    } else {
        s.to_string()
    }
}

fn place<W: egui::Widget>(ui: &mut egui::Ui, c: Pos2, size: Vec2, w: W) {
    rage_ui::place(ui, c, size, w);
}

fn knob(ui: &mut egui::Ui, c: Pos2, p: &FloatParam, setter: &ParamSetter) {
    let k = SkirtKnob::new(p, setter).diameter(56.0);
    let s = k.size();
    place(ui, c, s, k);
}

fn toggle(ui: &mut egui::Ui, c: Pos2, p: &BoolParam, setter: &ParamSetter, scale: f32) {
    let t = MiniToggle::new(p, setter).scale(scale);
    let s = t.size();
    place(ui, c, s, t);
}

fn draw_front(
    ui: &mut egui::Ui,
    params: &XHundredParams,
    setter: &ParamSetter,
    meters: &Meters,
    panel: Rect,
    grille: Rect,
) {
    let painter = ui.painter().clone();
    combo::panel(&painter, panel);
    let (bt, bb) = (panel.top() + 8.0, panel.bottom() - 8.0);
    let knob_y = panel.top() + 74.0;
    let label_y = panel.bottom() - 21.0;
    let tog_y = panel.bottom() - 42.0;
    let small_y = panel.bottom() - 68.0;

    let powered = params.mains.value();
    let lead = params.lead.value();
    let lit = |on: bool| if powered && on { 1.0 } else { 0.0 };

    // Input.
    combo::jack(&painter, Pos2::new(x::INPUT, knob_y + 6.0), 13.0);
    combo::silk(&painter, Pos2::new(x::INPUT, label_y), Align2::CENTER_CENTER, "INPUT", 12.0);

    for (a, b) in [x::BOX1, x::BOX2, x::BOX3, x::BOX4, x::BOX5] {
        combo::section_box(&painter, Rect::from_min_max(Pos2::new(a, bt), Pos2::new(b, bb)));
    }

    // LEDs: Rhythm, Lead (bracketed over DRIVE and LEAD), Master (boost on / not muted).
    let led_y = panel.top() + 24.0;
    combo::red_led(&painter, Pos2::new(x::RHYTHM, led_y), lit(!lead));
    let bracket = Stroke::new(1.2_f32, SILK);
    let by = led_y;
    painter.line_segment([Pos2::new(x::DRIVE, by + 9.0), Pos2::new(x::DRIVE, by)], bracket);
    painter.line_segment([Pos2::new(x::DRIVE, by), Pos2::new(x::LEAD, by)], bracket);
    painter.line_segment([Pos2::new(x::LEAD, by), Pos2::new(x::LEAD, by + 9.0)], bracket);
    combo::red_led(&painter, Pos2::new((x::DRIVE + x::LEAD) / 2.0, led_y), lit(lead));
    let master_led = if params.fs_boost.value() { params.boost_mute.value() } else { !params.boost_mute.value() };
    combo::red_led(&painter, Pos2::new(x::MASTER, led_y), lit(master_led));

    // Channel knobs with their switches (manual #8-#14).
    knob(ui, Pos2::new(x::RHYTHM, knob_y), &params.rhythm_volume, setter);
    knob(ui, Pos2::new(x::DRIVE, knob_y), &params.drive, setter);
    knob(ui, Pos2::new(x::LEAD, knob_y), &params.lead_volume, setter);
    knob(ui, Pos2::new(x::MASTER, knob_y), &params.master, setter);
    let toggles: [(f32, &BoolParam, &str); 4] = [
        (x::RHYTHM, &params.bright, "BRIGHT"),
        (x::DRIVE, &params.gain_switch, "GAIN"),
        (x::LEAD, &params.lead, "LEAD"),
        (x::MASTER, &params.fs_boost, "FS BOOST"),
    ];
    for (kx, p, small) in toggles {
        let tx = kx + 30.0;
        combo::silk(&painter, Pos2::new(tx, small_y), Align2::CENTER_CENTER, small, 8.5);
        toggle(ui, Pos2::new(tx, tog_y), p, setter, 0.9);
    }
    for (kx, label) in [(x::RHYTHM, "RHYTHM"), (x::DRIVE, "DRIVE"), (x::LEAD, "LEAD"), (x::MASTER, "MASTER")] {
        combo::silk(&painter, Pos2::new(kx - 6.0, label_y), Align2::CENTER_CENTER, label, 12.0);
    }

    // Active tone, presence, reverb.
    for (kx, p, label) in [
        (x::BASS, &params.bass, "BASS"),
        (x::MID, &params.mid, "MID"),
        (x::TREBLE, &params.treble, "TREBLE"),
        (x::PRESENCE, &params.presence, "PRESENCE"),
        (x::REVERB, &params.reverb, "REVERB"),
    ] {
        knob(ui, Pos2::new(kx, knob_y), p, setter);
        combo::silk(&painter, Pos2::new(kx, label_y), Align2::CENTER_CENTER, label, 12.0);
    }

    // Graphic EQ: scale lines across the faders, ±18 dB legend, frequency labels.
    let (eq_top, eq_bot) = (panel.top() + 26.0, panel.bottom() - 44.0);
    let eq_left = x::EQ0 - 18.0;
    let eq_right = x::EQ0 + 4.0 * x::EQ_STEP + 18.0;
    for i in 0..=6 {
        let y = eq_top + (eq_bot - eq_top) * i as f32 / 6.0;
        let w: f32 = if i == 3 { 1.2 } else { 0.8 };
        painter.line_segment([Pos2::new(eq_left, y), Pos2::new(eq_right, y)], Stroke::new(w, alpha(OUTLINE, 0.8)));
    }
    for (i, t) in [(0, "+18"), (3, "0"), (6, "-18")] {
        let y = eq_top + (eq_bot - eq_top) * i as f32 / 6.0;
        combo::silk(&painter, Pos2::new(eq_left - 4.0, y), Align2::RIGHT_CENTER, t, 9.0);
    }
    for (i, p) in params.geq().into_iter().enumerate() {
        let fx = x::EQ0 + x::EQ_STEP * i as f32;
        let s = EqSlider::new(p, setter, eq_bot - eq_top);
        let size = s.size();
        place(ui, Pos2::new(fx, (eq_top + eq_bot) / 2.0), size, s);
        combo::silk(&painter, Pos2::new(fx, label_y), Align2::CENTER_CENTER, GEQ_LABELS[i], 11.0);
    }
    // EQ assignment switch (manual #3): up = LEAD, down = RHY.
    combo::silk(&painter, Pos2::new(x::EQ_ASSIGN, knob_y - 30.0), Align2::CENTER_CENTER, "LEAD", 9.0);
    toggle(ui, Pos2::new(x::EQ_ASSIGN, knob_y), &params.eq_on_lead, setter, 0.8);
    combo::silk(&painter, Pos2::new(x::EQ_ASSIGN, knob_y + 30.0), Align2::CENTER_CENTER, "RHY", 9.0);

    // Operate / Standby (= cab IR on / off) and Power.
    let ty = knob_y - 10.0;
    combo::silk(&painter, Pos2::new(x::OPERATE, ty - 34.0), Align2::CENTER_CENTER, "OPERATE", 10.5);
    toggle(ui, Pos2::new(x::OPERATE, ty), &params.cab, setter, 1.0);
    combo::silk(&painter, Pos2::new(x::OPERATE, ty + 34.0), Align2::CENTER_CENTER, "STANDBY", 10.5);
    combo::silk(&painter, Pos2::new(x::POWER, ty - 34.0), Align2::CENTER_CENTER, "I", 11.0);
    toggle(ui, Pos2::new(x::POWER, ty), &params.mains, setter, 1.0);
    combo::silk(&painter, Pos2::new(x::POWER, ty + 34.0), Align2::CENTER_CENTER, "POWER", 10.5);

    // Model plate (our own name).
    let badge = Pos2::new((x::OPERATE + x::POWER) / 2.0, panel.bottom() - 30.0);
    painter.text(badge, Align2::CENTER_CENTER, "X-HUNDRED", theme::label(17.0), SILK);
    painter.text(
        badge + Vec2::new(0.0, 15.0),
        Align2::CENTER_CENTER,
        "SERIES IV",
        theme::label(10.0),
        alpha(SILK, 0.85),
    );

    // Grille, piping, speakers behind, nameplate.
    let spk_r = grille.height() * 0.40;
    let speakers = [
        (Pos2::new(grille.left() + grille.width() * 0.29, grille.center().y + 6.0), spk_r),
        (Pos2::new(grille.left() + grille.width() * 0.71, grille.center().y + 6.0), spk_r),
    ];
    combo::grille(ui, &painter, grille, &speakers);
    combo::piping(&painter, grille.shrink(6.0), 10.0);
    let out = meters.output.load(Ordering::Relaxed);
    if powered && params.cab.value() {
        // A faint warm glow from the tubes when it's loud.
        paint::radial_glow(
            &painter,
            Pos2::new(grille.center().x, grille.top() + 4.0),
            Vec2::new(420.0, 60.0),
            Color32::from_rgb(255, 120, 40),
            0.02 + 0.08 * (out * 2.0).min(1.0),
        );
    }
    combo::script_badge(
        &painter,
        Pos2::new(grille.right() - 44.0, grille.bottom() - 26.0),
        Align2::RIGHT_BOTTOM,
        "X-Hundred",
        46.0,
    );
}

fn draw_rear(
    ui: &mut egui::Ui,
    params: &XHundredParams,
    setter: &ParamSetter,
    meters: &Meters,
    loader: &Arc<CabLoader>,
    panel: Rect,
    grille: Rect,
) {
    let painter = ui.painter().clone();
    // Rear chassis plate.
    painter.rect_filled(panel.expand(3.0), 4.0, Color32::from_rgb(6, 6, 7));
    paint::rounded_gradient(&painter, panel, 3.0, Color32::from_rgb(40, 40, 43), Color32::from_rgb(20, 20, 22));
    paint::brushed(&painter.with_clip_rect(panel), panel, 0.03, 41);
    for c in [
        panel.left_top() + Vec2::new(12.0, 12.0),
        panel.right_top() + Vec2::new(-12.0, 12.0),
        panel.left_bottom() + Vec2::new(12.0, -12.0),
        panel.right_bottom() + Vec2::new(-12.0, -12.0),
    ] {
        paint::screw(&painter, c, 4.0, 0.7);
    }
    let (bt, bb) = (panel.top() + 10.0, panel.bottom() - 10.0);
    let label_y = panel.bottom() - 28.0;
    let mid_y = panel.top() + 70.0;

    // Rear jacks (for looks: the plugin's output is the speaker / line out).
    let mut cx = panel.left() + 66.0;
    combo::section_box(
        &painter,
        Rect::from_min_max(Pos2::new(panel.left() + 28.0, bt), Pos2::new(panel.left() + 330.0, bb)),
    );
    for (t1, t2) in [("SPEAKER", "OUTPUTS"), ("LINE", "OUT"), ("EFFECTS", "SEND"), ("EFFECTS", "RETURN")] {
        if t1 == "LINE" {
            xlr(&painter, Pos2::new(cx, mid_y));
        } else {
            combo::jack(&painter, Pos2::new(cx, mid_y - 14.0), 10.0);
            if t1 == "SPEAKER" {
                combo::jack(&painter, Pos2::new(cx, mid_y + 18.0), 10.0);
            }
        }
        combo::silk(&painter, Pos2::new(cx, label_y), Align2::CENTER_CENTER, t1, 9.5);
        combo::silk(&painter, Pos2::new(cx, label_y + 13.0), Align2::CENTER_CENTER, t2, 9.5);
        cx += 74.0;
    }

    // Working rear switches (manual #17, #18, #19).
    let sx = panel.left() + 410.0;
    combo::section_box(&painter, Rect::from_min_max(Pos2::new(sx - 50.0, bt), Pos2::new(sx + 400.0, bb)));
    let legends: [(&[&str], &str); 3] = [
        (&["4 Ω", "8 Ω", "16 Ω"], "SPEAKER OHMS"),
        (&["100 W", "50 W", "25 W"], "RMS POWER"),
        (&["6L6", "EL34"], "POWER TUBE BIAS"),
    ];
    for (i, (labels, title)) in legends.into_iter().enumerate() {
        let x = sx + 150.0 * i as f32;
        let n = labels.len();
        for (k, l) in labels.iter().enumerate() {
            let y: f32 = if n == 3 { mid_y - 20.0 + 20.0 * k as f32 } else { mid_y - 18.0 + 36.0 * k as f32 };
            combo::silk(&painter, Pos2::new(x + 22.0, y), Align2::LEFT_CENTER, l, 10.0);
        }
        let c = Pos2::new(x, mid_y);
        match i {
            0 => {
                let t = MiniToggle::stepped(&params.load, setter, 3);
                let s = t.size();
                place(ui, c, s, t);
            }
            1 => {
                let t = MiniToggle::stepped(&params.power, setter, 3);
                let s = t.size();
                place(ui, c, s, t);
            }
            _ => {
                let t = MiniToggle::stepped(&params.tubes, setter, 2);
                let s = t.size();
                place(ui, c, s, t);
            }
        }
        combo::silk(&painter, Pos2::new(x + 14.0, label_y + 6.0), Align2::CENTER_CENTER, title, 10.5);
    }

    // Footswitch jacks.
    let fx = panel.right() - 150.0;
    combo::section_box(&painter, Rect::from_min_max(Pos2::new(fx - 90.0, bt), Pos2::new(panel.right() - 28.0, bb)));
    din(&painter, Pos2::new(fx - 40.0, mid_y));
    combo::jack(&painter, Pos2::new(fx + 50.0, mid_y), 10.0);
    combo::silk(&painter, Pos2::new(fx - 40.0, label_y + 6.0), Align2::CENTER_CENTER, "FS44L", 10.5);
    combo::silk(&painter, Pos2::new(fx + 50.0, label_y + 6.0), Align2::CENTER_CENTER, "FS22", 10.5);

    // Open back: speaker magnets in the dark, then the cab IR unit and the footswitch.
    paint::rounded_gradient(&painter, grille, 8.0, Color32::from_rgb(18, 16, 15), Color32::from_rgb(6, 6, 6));
    for k in [0.29, 0.71] {
        let c = Pos2::new(grille.left() + grille.width() * k, grille.center().y + 6.0);
        painter.circle_filled(c, grille.height() * 0.40, Color32::from_rgb(12, 12, 12));
        painter.circle_stroke(c, grille.height() * 0.40, Stroke::new(3.0_f32, Color32::from_rgb(26, 26, 26)));
        paint::radial_circle(
            &painter,
            c,
            70.0,
            Color32::from_rgb(70, 70, 74),
            Color32::from_rgb(20, 20, 22),
            Vec2::new(-0.3, -0.4),
        );
    }

    let rack = Rect::from_min_max(
        grille.left_top() + Vec2::new(24.0, 24.0),
        Pos2::new(grille.right() - 24.0, grille.top() + 200.0),
    );
    let rm = RackMeters {
        input: meters.input.load(Ordering::Relaxed),
        output: meters.output.load(Ordering::Relaxed),
        gate: None,
    };
    cab_rack::draw(ui, rack, &RACK, loader, &params.cab, &params.output, setter, rm);
    painter.text(
        Pos2::new(rack.left() + 120.0, rack.top() + 22.0),
        Align2::LEFT_CENTER,
        format!("·  OPERATE / STANDBY on the front switches the IR  ·  built-in: {BUILT_IN_CAB}"),
        theme::label(10.5),
        RACK.muted,
    );

    // FS44L footswitch: CHANNEL, REVERB, LOOP (not modelled: use DAW inserts), BOOST / MUTE.
    let fs = Rect::from_min_size(Pos2::new(grille.center().x - 260.0, rack.bottom() + 46.0), Vec2::new(520.0, 150.0));
    painter.rect_filled(fs.translate(Vec2::new(0.0, 6.0)), 14.0, alpha(Color32::BLACK, 0.6));
    paint::rounded_gradient(&painter, fs, 14.0, Color32::from_rgb(44, 44, 48), Color32::from_rgb(18, 18, 20));
    painter.rect_stroke(fs, 14.0, Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.12)), egui::StrokeKind::Inside);
    painter.text(fs.left_top() + Vec2::new(18.0, 16.0), Align2::LEFT_CENTER, "FS44L", theme::label(12.0), SILK);
    painter.text(
        fs.right_top() + Vec2::new(-18.0, 16.0),
        Align2::RIGHT_CENTER,
        "MAP TO MIDI IN YOUR DAW",
        theme::label(9.5),
        alpha(SILK, 0.6),
    );
    let bm = if params.fs_boost.value() { "BOOST" } else { "MUTE" };
    let col_x = |i: usize| fs.left() + 80.0 + 120.0 * i as f32;
    let by = fs.center().y + 4.0;
    let buttons: [(&str, Option<&BoolParam>); 4] = [
        ("CHANNEL", Some(&params.lead)),
        ("REVERB", Some(&params.reverb_on)),
        ("LOOP", None),
        (bm, Some(&params.boost_mute)),
    ];
    for (i, (label, p)) in buttons.into_iter().enumerate() {
        if let Some(p) = p {
            let b = FootButton::new(p, setter);
            let s = b.size();
            place(ui, Pos2::new(col_x(i), by), s, b);
        } else {
            // The series loop is your DAW's insert chain, so this one does nothing.
            combo::red_led(&painter, Pos2::new(col_x(i), by - 25.0), 0.0);
            paint::radial_circle(
                &painter,
                Pos2::new(col_x(i), by + 11.0),
                13.5,
                Color32::from_rgb(110, 110, 114),
                Color32::from_rgb(44, 44, 48),
                Vec2::new(-0.3, -0.4),
            );
        }
        combo::silk(&painter, Pos2::new(col_x(i), fs.bottom() - 16.0), Align2::CENTER_CENTER, label, 10.5);
    }
}

/// XLR socket (for looks).
fn xlr(painter: &egui::Painter, c: Pos2) {
    painter.circle_filled(c + Vec2::new(1.0, 2.0), 17.0, alpha(Color32::BLACK, 0.6));
    paint::radial_circle(
        painter,
        c,
        16.0,
        Color32::from_rgb(190, 192, 198),
        Color32::from_rgb(70, 72, 78),
        Vec2::new(-0.3, -0.4),
    );
    painter.circle_filled(c, 11.0, Color32::from_rgb(14, 14, 16));
    for a in [-2.4f32, -0.7, 1.6] {
        painter.circle_filled(c + Vec2::angled(a) * 5.0, 1.8, Color32::from_rgb(180, 160, 90));
    }
}

/// 5-pin DIN socket (for looks).
fn din(painter: &egui::Painter, c: Pos2) {
    painter.circle_filled(c + Vec2::new(1.0, 2.0), 15.0, alpha(Color32::BLACK, 0.6));
    paint::radial_circle(
        painter,
        c,
        14.0,
        Color32::from_rgb(190, 192, 198),
        Color32::from_rgb(70, 72, 78),
        Vec2::new(-0.3, -0.4),
    );
    painter.circle_filled(c, 10.0, Color32::from_rgb(14, 14, 16));
    for i in 0..5 {
        let a = std::f32::consts::PI * (1.0 + i as f32 / 4.0);
        painter.circle_filled(c + Vec2::angled(a) * 6.0, 1.4, Color32::from_rgb(180, 160, 90));
    }
}
