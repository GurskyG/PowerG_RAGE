//! Rack-style cabinet unit shared by every amp: IR display, browse/load buttons, cab on/off,
//! output knob, in/out meters and an optional gate LED.

use crate::modern::{self, Palette, PillSwitch, RingKnob};
use crate::theme::{self, alpha};
use nih_plug::prelude::{BoolParam, FloatParam, ParamSetter};
use nih_plug_egui::egui::{self, Align2, Color32, Pos2, Rect, Stroke, Vec2};
use parking_lot::RwLock;
use rage_dsp::cab::CabLoader;
use std::sync::Arc;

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

/// Draw the cab unit as a modern card inside `rect` (about 1000 x 150 works well).
#[allow(clippy::too_many_arguments)]
pub fn draw(
    ui: &mut egui::Ui,
    rect: Rect,
    pal: &Palette,
    loader: &Arc<CabLoader>,
    cab: &BoolParam,
    output: &FloatParam,
    setter: &ParamSetter,
    meters: RackMeters,
) {
    let painter = ui.painter().clone();
    modern::card(&painter, rect, pal);
    modern::section_label(&painter, rect.left_top() + Vec2::new(22.0, 22.0), "CABINET", pal);

    // IR display: a dark inset with the IR name.
    let disp = Rect::from_min_max(
        rect.left_top() + Vec2::new(22.0, 40.0),
        Pos2::new(rect.left() + 470.0, rect.bottom() - 16.0),
    );
    painter.rect_filled(disp, 10.0, alpha(Color32::BLACK, 0.35));
    painter.rect_stroke(disp, 10.0, Stroke::new(1.0_f32, alpha(pal.muted, 0.15)), egui::StrokeKind::Inside);
    let status = loader.status();
    painter.text(
        disp.left_top() + Vec2::new(16.0, 14.0),
        Align2::LEFT_TOP,
        "IMPULSE RESPONSE",
        theme::label(11.0),
        pal.muted,
    );
    let mut name = status.name.clone();
    if name.chars().count() > 30 {
        name = name.chars().take(29).collect::<String>() + "…";
    }
    painter.text(disp.left_center() + Vec2::new(16.0, 4.0), Align2::LEFT_CENTER, &name, theme::label(24.0), pal.text);
    let (line, col) = if status.loading {
        ("Loading…".to_string(), pal.accent)
    } else if let Some(e) = &status.error {
        (e.clone(), theme::RAGE_RED)
    } else {
        let c = if cab.value() { "Cab on" } else { "Cab bypassed" };
        (format!("{c}  ·  {:.1} kHz", loader.sample_rate() / 1000.0), pal.muted)
    };
    painter.text(disp.left_bottom() + Vec2::new(16.0, -12.0), Align2::LEFT_BOTTOM, line, theme::label(12.0), col);

    // Browse / load.
    if modern::button(
        ui,
        Rect::from_min_size(Pos2::new(disp.right() - 92.0, disp.top() + 10.0), Vec2::new(80.0, 24.0)),
        "Built-in",
        pal,
    )
    .clicked()
    {
        loader.load(Default::default());
    }
    let bx = disp.right() + 18.0;
    let by = disp.top();
    if modern::button(ui, Rect::from_min_size(Pos2::new(bx, by), Vec2::new(46.0, 32.0)), "‹", pal).clicked() {
        loader.step(-1);
    }
    if modern::button(ui, Rect::from_min_size(Pos2::new(bx + 54.0, by), Vec2::new(46.0, 32.0)), "›", pal).clicked() {
        loader.step(1);
    }
    if modern::button(
        ui,
        Rect::from_min_size(Pos2::new(bx, disp.bottom() - 34.0), Vec2::new(100.0, 34.0)),
        "Load IR…",
        pal,
    )
    .clicked()
    {
        pick_ir(loader.clone());
    }

    // Cab on/off and output.
    let sx = bx + 175.0;
    let sw = PillSwitch::new(cab, setter, "OFF", "CAB", pal).width(110.0);
    crate::place(ui, Pos2::new(sx, rect.center().y + 6.0), sw.size(), sw);
    let k = RingKnob::new(output, setter, pal).diameter(40.0).bipolar(true);
    crate::place(ui, Pos2::new(sx + 112.0, rect.center().y + 6.0), k.size(), k);

    // Meters.
    let mx = rect.right() - 196.0;
    let db = rage_dsp::gain_to_db;
    let rows = [("IN", meters.input), ("OUT", meters.output)];
    for (i, (lab, v)) in rows.into_iter().enumerate() {
        let y = rect.top() + 56.0 + i as f32 * 30.0;
        painter.text(Pos2::new(mx, y), Align2::LEFT_CENTER, lab, theme::label(11.0), pal.muted);
        modern::meter_h(
            &painter,
            Rect::from_min_size(Pos2::new(mx + 34.0, y - 4.0), Vec2::new(140.0, 8.0)),
            db(v),
            pal,
        );
    }
    if let Some(gate) = meters.gate {
        let y = rect.top() + 116.0;
        painter.text(Pos2::new(mx, y), Align2::LEFT_CENTER, "GATE", theme::label(11.0), pal.muted);
        modern::status_dot(&painter, Pos2::new(mx + 40.0, y), theme::TOXIC, gate);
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
