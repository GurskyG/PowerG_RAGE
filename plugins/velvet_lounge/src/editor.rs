//! Velvet Lounge UI: smoky-blue tolex, a blue-grey grille with a cream script logo glowing softly,
//! cream knobs on a midnight-blue panel, a brass pilot lamp, and the shared cab rack in blue.

use crate::{Meters, VelvetLoungeParams};
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui};
use rage_dsp::cab::CabLoader;
use rage_ui::cab_rack::{self, RackMeters, RackStyle};
use rage_ui::egui::{Align2, Color32, Pos2, Rect, Stroke, Vec2};
use rage_ui::paint::{self, AmpStyle};
use rage_ui::theme::{self, alpha};
use rage_ui::widgets::{self, Knob, KnobStyle, ToggleSwitch};
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub const WIDTH: u32 = 1060;
pub const HEIGHT: u32 = 560;

const ICE: Color32 = Color32::from_rgb(150, 200, 255);

pub fn create(params: Arc<VelvetLoungeParams>, meters: Arc<Meters>, loader: Arc<CabLoader>) -> Option<Box<dyn Editor>> {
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

fn draw(
    ui: &mut egui::Ui,
    params: &VelvetLoungeParams,
    setter: &ParamSetter,
    meters: &Meters,
    loader: &Arc<CabLoader>,
) {
    let painter = ui.painter().clone();
    let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH as f32, HEIGHT as f32));
    paint::gradient_rect(&painter, full, Color32::from_rgb(20, 26, 36), Color32::from_rgb(6, 8, 12));

    // ---------------- Amp head ----------------
    let head = Rect::from_min_max(Pos2::new(16.0, 14.0), Pos2::new(WIDTH as f32 - 16.0, 384.0));
    let style = AmpStyle {
        tolex: Color32::from_rgb(52, 74, 100),
        piping: theme::CREAM,
        plate_top: Color32::from_rgb(34, 46, 66),
        plate_bottom: Color32::from_rgb(14, 20, 32),
        brushed: 0.08,
    };
    let face = paint::amp_head_styled(&painter, head, 21, style);

    // Grille cloth with the script logo.
    let grille =
        Rect::from_min_max(face.left_top() + Vec2::new(10.0, 10.0), Pos2::new(face.right() - 10.0, face.top() + 150.0));
    paint::grille(&painter, grille, Color32::from_rgb(40, 52, 70), Color32::from_rgb(96, 116, 142));
    painter.rect_stroke(grille, 4.0, Stroke::new(2.0_f32, alpha(Color32::BLACK, 0.7)), egui::StrokeKind::Inside);
    paint::radial_glow(&painter.with_clip_rect(grille), grille.center(), Vec2::new(360.0, 100.0), ICE, 0.25);
    paint::glow_text(
        &painter,
        grille.center() + Vec2::new(0.0, -8.0),
        Align2::CENTER_CENTER,
        "Velvet Lounge",
        theme::script(64.0),
        theme::CREAM,
        ICE,
        6.0,
    );
    painter.text(
        grille.center_bottom() + Vec2::new(0.0, -14.0),
        Align2::CENTER_CENTER,
        "P O W E R G    ·    W A R M   C L E A N   T U B E   C H A N N E L",
        theme::label(12.0),
        alpha(theme::CREAM, 0.7),
    );

    // Control strip: VOLUME | BRIGHT | BASS MIDDLE TREBLE | WARMTH MASTER | lamp
    let strip = Rect::from_min_max(Pos2::new(face.left(), grille.bottom() + 8.0), face.right_bottom());
    painter.line_segment(
        [strip.left_top() + Vec2::new(10.0, 0.0), strip.right_top() - Vec2::new(10.0, 0.0)],
        Stroke::new(1.0_f32, alpha(theme::CREAM, 0.15)),
    );
    let row_y = strip.center().y + 4.0;
    let knob = |p| {
        Knob::new(p, setter).diameter(46.0).style(KnobStyle::Cream).accent(theme::SOFT_AMBER).label_color(theme::CREAM)
    };
    let x0 = strip.left() + 70.0;
    let k = knob(&params.volume);
    rage_ui::place(ui, Pos2::new(x0, row_y), k.size(), k);
    rage_ui::place(
        ui,
        Pos2::new(x0 + 92.0, row_y - 4.0),
        Vec2::new(48.0, 86.0),
        ToggleSwitch::new(&params.bright, setter, "BRIGHT", "NORMAL"),
    );
    let tone: [&FloatParam; 5] = [&params.bass, &params.mid, &params.treble, &params.warmth, &params.master];
    for (i, p) in tone.into_iter().enumerate() {
        let gap = if i >= 3 { 30.0 } else { 0.0 };
        let k = knob(p);
        rage_ui::place(ui, Pos2::new(x0 + 200.0 + 100.0 * i as f32 + gap, row_y), k.size(), k);
    }
    for sep in [x0 + 146.0, x0 + 200.0 + 100.0 * 2.5 + 15.0] {
        painter.line_segment(
            [Pos2::new(sep, row_y - 50.0), Pos2::new(sep, row_y + 50.0)],
            Stroke::new(1.0_f32, alpha(theme::CREAM, 0.2)),
        );
    }
    widgets::jewel(&painter, Pos2::new(strip.right() - 46.0, row_y - 14.0), 11.0, theme::SOFT_AMBER);
    painter.text(
        Pos2::new(strip.right() - 46.0, row_y + 22.0),
        Align2::CENTER_CENTER,
        "ON",
        theme::label(11.0),
        alpha(theme::CREAM, 0.7),
    );

    // ---------------- Cab rack ----------------
    let rack = Rect::from_min_max(Pos2::new(16.0, 400.0), Pos2::new(WIDTH as f32 - 16.0, HEIGHT as f32 - 12.0));
    let rack_style = RackStyle {
        panel_top: Color32::from_rgb(40, 54, 74),
        panel_bottom: Color32::from_rgb(16, 22, 34),
        display: ICE,
        display_bg_top: Color32::from_rgb(8, 18, 32),
        display_bg_bottom: Color32::from_rgb(4, 8, 16),
        knob: KnobStyle::Cream,
        knob_accent: theme::SOFT_AMBER,
        print: theme::CREAM,
    };
    let rm = RackMeters {
        input: meters.input.load(Ordering::Relaxed),
        output: meters.output.load(Ordering::Relaxed),
        gate: None,
    };
    cab_rack::draw(ui, rack, &rack_style, loader, &params.cab, &params.output, setter, rm);
}
