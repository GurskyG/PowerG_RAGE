//! X-Hundred UI: the 2x12 combo itself. The front shows the control panel laid out as on the
//! hardware (labels from the owner's manual and schematic) above the grille; the rear shows the
//! rear-panel switches, the footswitch and the cab IR loader. Toggle with the tab under the grille.
//!
//! Photo-realistic: the cabinet, panels and every control are pre-rendered images (see
//! `art/render.py`, output in `assets/`); this file only places them and handles input.

use crate::{Meters, XHundredParams, BUILT_IN_CAB};
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui};
use rage_dsp::cab::CabLoader;
use rage_ui::cab_rack::{self, RackMeters};
use rage_ui::combo::SILK;
use rage_ui::egui::{Align2, Color32, Id, Pos2, Rect, Sense, Stroke, Vec2};
use rage_ui::modern::Palette;
use rage_ui::paint;
use rage_ui::sprite::{self, Sheet, SpriteButton, SpriteKnob, SpriteSlider, SpriteToggle};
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

/// Front-panel x positions (points). The art in `assets/` is rendered from the same numbers in
/// `art/render.py`: change both together.
mod x {
    pub const RHYTHM: f32 = 224.0;
    pub const DRIVE: f32 = 293.0;
    pub const LEAD: f32 = 362.0;
    pub const MASTER: f32 = 431.0;
    pub const BASS: f32 = 514.0;
    pub const MID: f32 = 584.0;
    pub const TREBLE: f32 = 654.0;
    pub const PRESENCE: f32 = 734.0;
    pub const REVERB: f32 = 814.0;
    pub const EQ0: f32 = 900.0;
    pub const EQ_STEP: f32 = 29.0;
    pub const EQ_ASSIGN: f32 = 1046.0;
    pub const OPERATE: f32 = 1104.0;
    pub const POWER: f32 = 1144.0;
}

/// Pre-rendered art (plugins/x_hundred/art/render.py, 2 pixels per point).
struct Art {
    front: Sheet,
    rear: Sheet,
    knob: Sheet,
    toggle: Sheet,
    eq_cap: Sheet,
    led: Sheet,
    foot: Sheet,
}

impl Art {
    fn get(ctx: &egui::Context) -> Art {
        let full = [WIDTH as usize * 2, HEIGHT as usize * 2];
        Art {
            front: Sheet::load(ctx, "x-hundred-front", include_bytes!("../assets/front.png"), full, 1),
            rear: Sheet::load(ctx, "x-hundred-rear", include_bytes!("../assets/rear.png"), full, 1),
            knob: Sheet::load(ctx, "x-hundred-knob", include_bytes!("../assets/knob.png"), [152, 152], 128),
            toggle: Sheet::load(ctx, "x-hundred-toggle", include_bytes!("../assets/toggle.png"), [64, 112], 3),
            eq_cap: Sheet::load(ctx, "x-hundred-eq-cap", include_bytes!("../assets/eq_cap.png"), [60, 44], 1),
            led: Sheet::load(ctx, "x-hundred-led", include_bytes!("../assets/led.png"), [32, 32], 2),
            foot: Sheet::load(ctx, "x-hundred-foot", include_bytes!("../assets/footswitch.png"), [96, 96], 2),
        }
    }
}

const KNOB_FRAME: Vec2 = Vec2::splat(76.0);
const KNOB_HIT: Vec2 = Vec2::splat(56.0);
const TOGGLE_FRAME: Vec2 = Vec2::new(32.0, 56.0);
const LED_GLOW: Color32 = Color32::from_rgb(255, 40, 20);

fn draw(ui: &mut egui::Ui, params: &XHundredParams, setter: &ParamSetter, meters: &Meters, loader: &Arc<CabLoader>) {
    let painter = ui.painter().clone();
    let art = Art::get(ui.ctx());
    let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH as f32, HEIGHT as f32));
    let rear_id = Id::new("x-hundred-rear-view");
    let rear = ui.ctx().data(|d| d.get_temp::<bool>(rear_id)).unwrap_or(false);

    let panel = Rect::from_min_max(Pos2::new(112.0, 114.0), Pos2::new(WIDTH as f32 - 112.0, 292.0));
    let grille = Rect::from_min_max(Pos2::new(78.0, 322.0), Pos2::new(WIDTH as f32 - 78.0, HEIGHT as f32 - 62.0));

    if rear {
        art.rear.draw(&painter, full, 0);
        draw_rear(ui, params, setter, meters, loader, &art, panel, grille);
    } else {
        art.front.draw(&painter, full, 0);
        draw_front(ui, params, setter, meters, &art, panel, grille);
    }

    // View tab on the bottom strip.
    let tab = Rect::from_center_size(Pos2::new(full.center().x, HEIGHT as f32 - 39.0), Vec2::new(340.0, 26.0));
    let resp = ui.interact(tab, Id::new("x-hundred-view-tab"), Sense::click());
    if resp.clicked() {
        ui.ctx().data_mut(|d| d.insert_temp(rear_id, !rear));
    }
    let hot = resp.hovered();
    painter.rect_filled(tab, 13.0, alpha(Color32::BLACK, if hot { 0.6 } else { 0.4 }));
    painter.rect_stroke(
        tab,
        13.0,
        Stroke::new(1.0_f32, alpha(SILK, if hot { 0.5 } else { 0.18 })),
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

fn knob(ui: &mut egui::Ui, art: &Art, c: Pos2, p: &FloatParam, setter: &ParamSetter) {
    let k = SpriteKnob::new(p, setter, &art.knob, KNOB_FRAME, KNOB_HIT);
    let s = k.size();
    rage_ui::place(ui, c, s, k);
}

fn toggle<P: Param>(ui: &mut egui::Ui, art: &Art, c: Pos2, t: SpriteToggleSpec<'_, P>, setter: &ParamSetter) {
    let frame = TOGGLE_FRAME * t.scale;
    let w = match t.positions {
        None => SpriteToggle::new(t.param, setter, &art.toggle, frame),
        Some(n) => SpriteToggle::stepped(t.param, setter, &art.toggle, frame, n),
    };
    let s = w.size();
    rage_ui::place(ui, c, s, w);
}

struct SpriteToggleSpec<'a, P: Param> {
    param: &'a P,
    positions: Option<usize>,
    scale: f32,
}

fn bool_toggle(param: &BoolParam, scale: f32) -> SpriteToggleSpec<'_, BoolParam> {
    SpriteToggleSpec { param, positions: None, scale }
}

fn draw_front(
    ui: &mut egui::Ui,
    params: &XHundredParams,
    setter: &ParamSetter,
    meters: &Meters,
    art: &Art,
    panel: Rect,
    grille: Rect,
) {
    let painter = ui.painter().clone();
    let knob_y = panel.top() + 74.0;
    let tog_y = panel.bottom() - 42.0;

    let powered = params.mains.value();
    let lead = params.lead.value();
    let lit = |on: bool| if powered && on { 1.0 } else { 0.0 };

    // LEDs: Rhythm, Lead (bracketed over DRIVE and LEAD), Master (boost on / not muted).
    let led_y = panel.top() + 24.0;
    let master_led = if params.fs_boost.value() { params.boost_mute.value() } else { !params.boost_mute.value() };
    for (lx, on) in [(x::RHYTHM, !lead), ((x::DRIVE + x::LEAD) / 2.0, lead), (x::MASTER, master_led)] {
        sprite::led(&painter, &art.led, Pos2::new(lx, led_y), 16.0, lit(on), LED_GLOW);
    }

    // Channel knobs with their switches (manual #8-#14).
    knob(ui, art, Pos2::new(x::RHYTHM, knob_y), &params.rhythm_volume, setter);
    knob(ui, art, Pos2::new(x::DRIVE, knob_y), &params.drive, setter);
    knob(ui, art, Pos2::new(x::LEAD, knob_y), &params.lead_volume, setter);
    knob(ui, art, Pos2::new(x::MASTER, knob_y), &params.master, setter);
    for (kx, p) in [
        (x::RHYTHM, &params.bright),
        (x::DRIVE, &params.gain_switch),
        (x::LEAD, &params.lead),
        (x::MASTER, &params.fs_boost),
    ] {
        toggle(ui, art, Pos2::new(kx + 30.0, tog_y), bool_toggle(p, 0.9), setter);
    }

    // Active tone, presence, reverb.
    for (kx, p) in [
        (x::BASS, &params.bass),
        (x::MID, &params.mid),
        (x::TREBLE, &params.treble),
        (x::PRESENCE, &params.presence),
        (x::REVERB, &params.reverb),
    ] {
        knob(ui, art, Pos2::new(kx, knob_y), p, setter);
    }

    // Graphic EQ faders (scale and slots are printed on the panel).
    let (eq_top, eq_bot) = (panel.top() + 26.0, panel.bottom() - 44.0);
    for (i, p) in params.geq().into_iter().enumerate() {
        let fx = x::EQ0 + x::EQ_STEP * i as f32;
        let s = SpriteSlider::new(p, setter, &art.eq_cap, Vec2::new(30.0, 22.0), eq_bot - eq_top);
        let size = s.size();
        rage_ui::place(ui, Pos2::new(fx, (eq_top + eq_bot) / 2.0), size, s);
    }
    // EQ assignment switch (manual #3): up = LEAD, down = RHY.
    toggle(ui, art, Pos2::new(x::EQ_ASSIGN, knob_y), bool_toggle(&params.eq_on_lead, 0.8), setter);

    // Operate / Standby (= cab IR on / off) and Power.
    let ty = knob_y - 10.0;
    toggle(ui, art, Pos2::new(x::OPERATE, ty), bool_toggle(&params.cab, 1.0), setter);
    toggle(ui, art, Pos2::new(x::POWER, ty), bool_toggle(&params.mains, 1.0), setter);

    // A faint warm glow from the tubes through the top of the grille when it's loud.
    let out = meters.output.load(Ordering::Relaxed);
    if powered && params.cab.value() {
        paint::radial_glow(
            &painter.with_clip_rect(grille.shrink(10.0)),
            Pos2::new(grille.center().x, grille.top() + 4.0),
            Vec2::new(420.0, 60.0),
            Color32::from_rgb(255, 120, 40),
            0.015 + 0.06 * (out * 2.0).min(1.0),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_rear(
    ui: &mut egui::Ui,
    params: &XHundredParams,
    setter: &ParamSetter,
    meters: &Meters,
    loader: &Arc<CabLoader>,
    art: &Art,
    panel: Rect,
    grille: Rect,
) {
    let painter = ui.painter().clone();
    let mid_y = panel.top() + 70.0;

    // Working rear switches (manual #17, #18, #19); legends are printed on the plate.
    let sx = panel.left() + 410.0;
    let c = |i: usize| Pos2::new(sx + 150.0 * i as f32, mid_y);
    toggle(ui, art, c(0), SpriteToggleSpec { param: &params.load, positions: Some(3), scale: 1.0 }, setter);
    toggle(ui, art, c(1), SpriteToggleSpec { param: &params.power, positions: Some(3), scale: 1.0 }, setter);
    toggle(ui, art, c(2), SpriteToggleSpec { param: &params.tubes, positions: Some(2), scale: 1.0 }, setter);

    // The cab IR unit across the open back.
    let rack = Rect::from_min_max(
        grille.left_top() + Vec2::new(24.0, 24.0),
        Pos2::new(grille.right() - 24.0, grille.top() + 200.0),
    );
    painter.rect_filled(rack.translate(Vec2::new(0.0, 8.0)).expand(2.0), 12.0, alpha(Color32::BLACK, 0.5));
    let rm = RackMeters {
        input: meters.input.load(Ordering::Relaxed),
        output: meters.output.load(Ordering::Relaxed),
        gate: Some(meters.gate.load(Ordering::Relaxed)),
    };
    cab_rack::draw(ui, rack, &RACK, loader, &params.cab, &params.output, setter, rm);
    // Noise gate threshold, next to the gate LED.
    knob(ui, art, Pos2::new(rack.right() - 110.0, rack.top() + 118.0), &params.gate, setter);
    painter.text(
        Pos2::new(rack.left() + 120.0, rack.top() + 22.0),
        Align2::LEFT_CENTER,
        format!("·  OPERATE / STANDBY on the front switches the IR  ·  built-in: {BUILT_IN_CAB}"),
        theme::label(10.5),
        RACK.muted,
    );

    // FS44L footswitch (box and labels are in the art): CHANNEL, REVERB, LOOP (not modelled:
    // use DAW inserts), BOOST / MUTE.
    let fs = Rect::from_min_size(Pos2::new(grille.center().x - 260.0, rack.bottom() + 46.0), Vec2::new(520.0, 150.0));
    let col_x = |i: usize| fs.left() + 80.0 + 120.0 * i as f32;
    let by = fs.center().y + 4.0;
    let powered = params.mains.value();
    let buttons: [Option<&BoolParam>; 4] =
        [Some(&params.lead), Some(&params.reverb_on), None, Some(&params.boost_mute)];
    for (i, p) in buttons.into_iter().enumerate() {
        let at = Pos2::new(col_x(i), by + 11.0);
        let on = p.is_some_and(|p| p.value());
        sprite::led(
            &painter,
            &art.led,
            Pos2::new(col_x(i), by - 25.0),
            16.0,
            if powered && on { 1.0 } else { 0.0 },
            LED_GLOW,
        );
        match p {
            Some(p) => {
                let b = SpriteButton::new(p, setter, &art.foot, Vec2::splat(48.0));
                let s = b.size();
                rage_ui::place(ui, at, s, b);
            }
            None => art.foot.draw(&painter, Rect::from_center_size(at, Vec2::splat(48.0)), 0),
        }
    }
}
