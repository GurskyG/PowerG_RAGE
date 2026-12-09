//! Rack-style cabinet unit shared by every amp: IR display, browse/load buttons, cab on/off,
//! output knob, in/out meters and an optional gate LED.

use crate::paint;
use crate::theme::{self, alpha, mix};
use crate::widgets::{self, Knob, KnobStyle, ToggleSwitch};
use nih_plug::prelude::{BoolParam, FloatParam, ParamSetter};
use nih_plug_egui::egui::{self, Align2, Color32, Pos2, Rect, Stroke, Vec2};
use parking_lot::RwLock;
use rage_dsp::cab::CabLoader;
use std::sync::Arc;

/// Colours and knob look for the rack.
#[derive(Clone, Copy, Debug)]
pub struct RackStyle {
    pub panel_top: Color32,
    pub panel_bottom: Color32,
    /// Display text colour (amber for RAGE, soft blue for Velvet...).
    pub display: Color32,
    pub display_bg_top: Color32,
    pub display_bg_bottom: Color32,
    pub knob: KnobStyle,
    pub knob_accent: Color32,
    pub print: Color32,
}

impl Default for RackStyle {
    fn default() -> Self {
        Self {
            panel_top: Color32::from_rgb(46, 47, 52),
            panel_bottom: Color32::from_rgb(20, 20, 24),
            display: Color32::from_rgb(255, 170, 40),
            display_bg_top: Color32::from_rgb(26, 16, 6),
            display_bg_bottom: Color32::from_rgb(12, 8, 4),
            knob: KnobStyle::Pedal,
            knob_accent: Color32::from_rgb(255, 170, 40),
            print: theme::BONE,
        }
    }
}

/// Live values for the meters. Levels are linear peak; `gate` is 0..1 or `None` for no gate LED.
pub struct RackMeters {
    pub input: f32,
    pub output: f32,
    pub gate: Option<f32>,
}

/// Copy the successfully loaded IR path into the plugin's persisted field so the DAW project
/// remembers it. Call once per frame from the editor.
pub fn sync_ir_path(persisted: &RwLock<String>, loader: &CabLoader) {
    let st = loader.status();
    if !st.loading && st.error.is_none() && *persisted.read() != st.path {
        *persisted.write() = st.path;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    ui: &mut egui::Ui,
    rack: Rect,
    style: &RackStyle,
    loader: &Arc<CabLoader>,
    cab: &BoolParam,
    output: &FloatParam,
    setter: &ParamSetter,
    meters: RackMeters,
) {
    let painter = ui.painter().clone();
    paint::shadow(&painter, rack, 6.0, 10.0);
    paint::rounded_gradient(&painter, rack, 6.0, style.panel_top, style.panel_bottom);
    paint::brushed(&painter.with_clip_rect(rack), rack, 0.08, 99);
    for x in [rack.left() + 16.0, rack.right() - 16.0] {
        for y in [rack.top() + 22.0, rack.bottom() - 22.0] {
            paint::screw(&painter, Pos2::new(x, y), 5.0, x * 0.1);
        }
    }

    // IR display with scanlines.
    let lcd = Rect::from_min_max(
        Pos2::new(rack.left() + 40.0, rack.top() + 18.0),
        Pos2::new(rack.left() + 520.0, rack.bottom() - 18.0),
    );
    painter.rect_filled(lcd.expand(3.0), 6.0, Color32::from_rgb(8, 8, 8));
    paint::gradient_rect(&painter, lcd, style.display_bg_top, style.display_bg_bottom);
    let mut y = lcd.top();
    while y < lcd.bottom() {
        painter.line_segment(
            [Pos2::new(lcd.left(), y), Pos2::new(lcd.right(), y)],
            Stroke::new(1.0_f32, alpha(Color32::BLACK, 0.35)),
        );
        y += 3.0;
    }
    let status = loader.status();
    let disp = style.display;
    painter.text(
        lcd.left_top() + Vec2::new(12.0, 10.0),
        Align2::LEFT_TOP,
        "CAB  IMPULSE RESPONSE",
        theme::label(11.0),
        alpha(disp, 0.6),
    );
    let mut name = status.name.clone();
    if name.chars().count() > 34 {
        name = name.chars().take(33).collect::<String>() + "…";
    }
    let name_pos = lcd.left_center() + Vec2::new(12.0, 2.0);
    for d in [Vec2::new(-1.0, 0.0), Vec2::new(1.0, 0.0), Vec2::new(0.0, -1.0), Vec2::new(0.0, 1.0)] {
        painter.text(name_pos + d * 1.5, Align2::LEFT_CENTER, &name, theme::label(26.0), alpha(disp, 0.12));
    }
    painter.text(name_pos, Align2::LEFT_CENTER, &name, theme::label(26.0), mix(disp, Color32::WHITE, 0.25));
    let (line, col) = if status.loading {
        ("LOADING…".to_string(), disp)
    } else if let Some(e) = &status.error {
        (e.to_uppercase(), theme::RAGE_RED)
    } else {
        let c = if cab.value() { "CAB ON" } else { "CAB BYPASSED" };
        (format!("{c}   ·   {:.1} kHz", loader.sample_rate() / 1000.0), alpha(disp, 0.7))
    };
    painter.text(lcd.left_bottom() + Vec2::new(12.0, -10.0), Align2::LEFT_BOTTOM, line, theme::label(11.0), col);

    // Browse buttons.
    let bx = lcd.right() + 20.0;
    let by = lcd.top();
    if widgets::plate_button(ui, Rect::from_min_size(Pos2::new(bx, by), Vec2::new(40.0, 30.0)), "◀").clicked() {
        loader.step(-1);
    }
    if widgets::plate_button(ui, Rect::from_min_size(Pos2::new(bx + 46.0, by), Vec2::new(40.0, 30.0)), "▶").clicked()
    {
        loader.step(1);
    }
    if widgets::plate_button(ui, Rect::from_min_size(Pos2::new(bx, by + 38.0), Vec2::new(86.0, 30.0)), "LOAD IR")
        .clicked()
    {
        pick_ir(loader.clone());
    }
    if widgets::plate_button(ui, Rect::from_min_size(Pos2::new(bx, by + 76.0), Vec2::new(86.0, 26.0)), "BUILT-IN")
        .clicked()
    {
        loader.load(Default::default());
    }

    let cab_x = bx + 140.0;
    crate::place(
        ui,
        Pos2::new(cab_x, rack.center().y),
        Vec2::new(48.0, 86.0),
        ToggleSwitch::new(cab, setter, "CAB", "OFF"),
    );
    let k =
        Knob::new(output, setter).diameter(44.0).style(style.knob).accent(style.knob_accent).label_color(style.print);
    crate::place(ui, Pos2::new(cab_x + 100.0, rack.center().y + 2.0), k.size(), k);

    // Meters and gate LED.
    let mx = rack.right() - 150.0;
    let db = rage_dsp::gain_to_db;
    widgets::meter(
        &painter,
        Rect::from_min_size(Pos2::new(mx, rack.top() + 18.0), Vec2::new(16.0, 96.0)),
        db(meters.input),
    );
    widgets::meter(
        &painter,
        Rect::from_min_size(Pos2::new(mx + 26.0, rack.top() + 18.0), Vec2::new(16.0, 96.0)),
        db(meters.output),
    );
    let lab = alpha(style.print, 0.7);
    painter.text(Pos2::new(mx + 8.0, rack.bottom() - 12.0), Align2::CENTER_CENTER, "IN", theme::label(10.0), lab);
    painter.text(Pos2::new(mx + 34.0, rack.bottom() - 12.0), Align2::CENTER_CENTER, "OUT", theme::label(10.0), lab);
    if let Some(gate) = meters.gate {
        widgets::led(&painter, Pos2::new(mx + 86.0, rack.center().y - 10.0), 6.0, theme::TOXIC, gate);
        painter.text(
            Pos2::new(mx + 86.0, rack.center().y + 16.0),
            Align2::CENTER_CENTER,
            "GATE",
            theme::label(10.0),
            lab,
        );
    }
}

/// Open a file picker for a WAV IR. The pick runs on its own thread where the OS allows it, so the
/// UI keeps animating; macOS requires dialogs on the main thread.
pub fn pick_ir(loader: Arc<CabLoader>) {
    let start_dir = std::path::PathBuf::from(loader.status().path).parent().map(|p| p.to_path_buf());
    let pick = move || {
        let mut dialog =
            rfd::FileDialog::new().add_filter("Impulse response (WAV)", &["wav", "WAV"]).set_title("Load cab IR");
        if let Some(dir) = &start_dir {
            dialog = dialog.set_directory(dir);
        }
        if let Some(path) = dialog.pick_file() {
            loader.load(path);
        }
    };
    if cfg!(target_os = "macos") {
        pick();
    } else {
        std::thread::spawn(pick);
    }
}
