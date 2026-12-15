//! The modern PowerG look: flat dark surfaces, soft depth, accent-coloured value rings, pill
//! switches and power buttons. Each plugin family keeps its identity through a [`Palette`].
//!
//! Typical editor:
//! ```ignore
//! let pal = modern::RAGE;
//! modern::background(&painter, full, &pal);
//! modern::card(&painter, rect, &pal);
//! modern::section_label(&painter, pos, "TONE", &pal);
//! rage_ui::place(ui, c, Knob::size_for(56.0), Knob::new(&p.drive, setter).diameter(56.0).palette(&pal));
//! ```

use crate::paint::{self, rounded_gradient};
use crate::theme::{self, alpha, mix};
use nih_plug::prelude::{Param, ParamSetter};
use nih_plug_egui::egui::{self, Align2, Color32, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2, Widget};
use std::f32::consts::PI;

/// Colours for one plugin family.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg_top: Color32,
    pub bg_bottom: Color32,
    /// Card fill (top and bottom of a subtle gradient).
    pub card_top: Color32,
    pub card_bottom: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    /// Value rings, active switches, glows.
    pub accent: Color32,
    /// Secondary highlight (meters' hot end, second accent).
    pub accent2: Color32,
    /// Knob cap colour.
    pub cap: Color32,
}

/// RAGE family: near-black with blood red.
pub const RAGE: Palette = Palette {
    bg_top: Color32::from_rgb(22, 14, 16),
    bg_bottom: Color32::from_rgb(8, 8, 10),
    card_top: Color32::from_rgb(30, 28, 32),
    card_bottom: Color32::from_rgb(20, 19, 22),
    border: Color32::from_rgba_premultiplied(18, 18, 18, 18),
    text: Color32::from_rgb(238, 234, 230),
    muted: Color32::from_rgb(140, 132, 134),
    accent: Color32::from_rgb(240, 40, 48),
    accent2: Color32::from_rgb(255, 140, 60),
    cap: Color32::from_rgb(44, 42, 46),
};

/// Velvet family: smoky blue with cream.
pub const VELVET: Palette = Palette {
    bg_top: Color32::from_rgb(24, 36, 54),
    bg_bottom: Color32::from_rgb(10, 15, 24),
    card_top: Color32::from_rgb(34, 48, 68),
    card_bottom: Color32::from_rgb(24, 34, 50),
    border: Color32::from_rgba_premultiplied(20, 22, 24, 22),
    text: Color32::from_rgb(244, 236, 214),
    muted: Color32::from_rgb(150, 164, 184),
    accent: Color32::from_rgb(242, 222, 176),
    accent2: Color32::from_rgb(255, 190, 110),
    cap: Color32::from_rgb(236, 226, 200),
};

/// Window background: soft vertical gradient plus a faint accent glow at the top.
pub fn background(painter: &egui::Painter, rect: Rect, pal: &Palette) {
    paint::gradient_rect(painter, rect, pal.bg_top, pal.bg_bottom);
    paint::radial_glow(
        painter,
        Pos2::new(rect.center().x, rect.top()),
        Vec2::new(rect.width() * 0.6, rect.height() * 0.35),
        pal.accent,
        0.06,
    );
}

/// Pedal layout helper: paints the background and a full-size rounded pedal card, and returns
/// the card rect.
pub fn pedal_shell(painter: &egui::Painter, full: Rect, pal: &Palette) -> Rect {
    background(painter, full, pal);
    let body = full.shrink(14.0);
    card_radius(painter, body, 24.0, pal);
    body
}

/// Rounded panel with a soft shadow and a hairline border.
pub fn card(painter: &egui::Painter, rect: Rect, pal: &Palette) {
    card_radius(painter, rect, 14.0, pal);
}

pub fn card_radius(painter: &egui::Painter, rect: Rect, radius: f32, pal: &Palette) {
    for i in 0..6 {
        let t = i as f32 / 6.0;
        let r = rect.expand(10.0 * (1.0 - t)).translate(Vec2::new(0.0, 6.0));
        painter.rect_filled(r, radius + 10.0 * (1.0 - t), alpha(Color32::BLACK, 0.04 + 0.04 * t));
    }
    rounded_gradient(painter, rect, radius, pal.card_top, pal.card_bottom);
    painter.rect_stroke(rect, radius, Stroke::new(1.0_f32, pal.border), egui::StrokeKind::Inside);
    // Top-edge highlight.
    painter.line_segment(
        [rect.left_top() + Vec2::new(radius, 0.5), rect.right_top() + Vec2::new(-radius, 0.5)],
        Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.07)),
    );
}

/// Small uppercase section heading with a short accent bar.
pub fn section_label(painter: &egui::Painter, pos: Pos2, text: &str, pal: &Palette) {
    painter.rect_filled(Rect::from_min_size(pos + Vec2::new(0.0, -5.0), Vec2::new(3.0, 10.0)), 1.5, pal.accent);
    painter.text(pos + Vec2::new(9.0, 0.0), Align2::LEFT_CENTER, text, theme::label(12.0), pal.muted);
}

/// A thin divider line.
pub fn divider(painter: &egui::Painter, a: Pos2, b: Pos2, pal: &Palette) {
    painter.line_segment([a, b], Stroke::new(1.0_f32, alpha(pal.muted, 0.18)));
}

/// Status dot with a soft glow.
pub fn status_dot(painter: &egui::Painter, center: Pos2, color: Color32, level: f32) {
    let level = level.clamp(0.0, 1.0);
    if level > 0.01 {
        paint::radial_glow(painter, center, Vec2::splat(14.0), color, 0.55 * level);
    }
    painter.circle_filled(center, 4.0, mix(alpha(color, 0.25), color, level));
}

// ------------------------------------------------------------------------------------------------
// Knob

const START: f32 = -0.75 * PI;
const SWEEP: f32 = 1.5 * PI;

fn dir(angle: f32) -> Vec2 {
    Vec2::new(angle.sin(), -angle.cos())
}

fn arc(center: Pos2, r: f32, from: f32, to: f32) -> Vec<Pos2> {
    let n = ((to - from).abs() / 0.04).ceil().max(2.0) as usize;
    (0..=n).map(|i| center + dir(from + (to - from) * i as f32 / n as f32) * r).collect()
}

/// Modern ring knob: dark (or cream) cap, accent value ring, label and live value underneath.
/// Same controls as the classic knob: drag, Shift for fine, scroll, double-click to reset.
pub struct RingKnob<'a, P: Param> {
    param: &'a P,
    setter: &'a ParamSetter<'a>,
    diameter: f32,
    pal: Palette,
    label: Option<String>,
    /// Fill the ring from the centre (for cut/boost controls).
    bipolar: bool,
    /// Number of scale ticks printed around the knob (0 = none).
    ticks: usize,
    /// Machined metal cap with a knurled edge (the Luxe look).
    knurl: bool,
    /// A "sweet spot" notch scratched into the scale at this normalised position.
    mark: Option<f32>,
}

impl<'a, P: Param> RingKnob<'a, P> {
    pub fn new(param: &'a P, setter: &'a ParamSetter<'a>, pal: &Palette) -> Self {
        Self {
            param,
            setter,
            diameter: 52.0,
            pal: *pal,
            label: None,
            bipolar: false,
            ticks: 0,
            knurl: false,
            mark: None,
        }
    }
    pub fn diameter(mut self, d: f32) -> Self {
        self.diameter = d;
        self
    }
    pub fn label(mut self, l: impl Into<String>) -> Self {
        self.label = Some(l.into());
        self
    }
    pub fn bipolar(mut self, b: bool) -> Self {
        self.bipolar = b;
        self
    }
    /// Print `n` scale ticks around the ring (11 gives a classic 0..10 scale).
    pub fn ticks(mut self, n: usize) -> Self {
        self.ticks = n;
        self
    }
    /// Machined, knurled metal cap.
    pub fn knurl(mut self, k: bool) -> Self {
        self.knurl = k;
        self
    }
    /// Scratch a "sweet spot" notch into the scale at normalised position `norm` (0..1).
    pub fn mark(mut self, norm: f32) -> Self {
        self.mark = Some(norm.clamp(0.0, 1.0));
        self
    }
    /// Override the ring colour (e.g. one colour per EQ band).
    pub fn accent(mut self, c: Color32) -> Self {
        self.pal.accent = c;
        self
    }
    pub fn size(&self) -> Vec2 {
        Self::size_for(self.diameter)
    }
    /// Space a knob of this diameter takes, including its label and value.
    pub fn size_for(diameter: f32) -> Vec2 {
        Vec2::new(diameter * 1.6, diameter * 1.4 + 36.0)
    }
}

impl<P: Param> Widget for RingKnob<'_, P> {
    fn ui(self, ui: &mut Ui) -> Response {
        let size = self.size();
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        crate::widgets::handle_param_input(ui, &response, self.param, self.setter, 0.005);
        let painter = ui.painter_at(rect.expand(10.0));
        let pal = &self.pal;
        let r = self.diameter / 2.0;
        let center = Pos2::new(rect.center().x, rect.top() + self.diameter * 0.7);
        let norm = self.param.unmodulated_normalized_value();
        let hot = response.hovered() || response.dragged();

        // Track and value ring.
        let ring_r = r * 1.18;
        let w = (r * 0.13).max(3.0);
        painter.add(Shape::line(arc(center, ring_r, START, START + SWEEP), Stroke::new(w, alpha(pal.muted, 0.18))));
        let (from, to) =
            if self.bipolar { (START + SWEEP * 0.5, START + SWEEP * norm) } else { (START, START + SWEEP * norm) };
        if (to - from).abs() > 0.01 {
            let (a, b) = if from < to { (from, to) } else { (to, from) };
            let pts = arc(center, ring_r, a, b);
            painter
                .add(Shape::line(pts.clone(), Stroke::new(w * 2.6, alpha(pal.accent, if hot { 0.22 } else { 0.12 }))));
            painter.add(Shape::line(pts, Stroke::new(w, pal.accent)));
        }
        // End-cap dot on the ring.
        let end = center + dir(START + SWEEP * norm) * ring_r;
        painter.circle_filled(end, w * 0.9, mix(pal.accent, Color32::WHITE, 0.35));

        // Scale ticks outside the ring.
        if self.ticks > 1 {
            for i in 0..self.ticks {
                let t = i as f32 / (self.ticks - 1) as f32;
                let d = dir(START + SWEEP * t);
                let major = i == 0 || i == self.ticks - 1 || (self.ticks == 11 && i == 5);
                let (a, b) = (ring_r + w + 2.5, ring_r + w + if major { 7.0 } else { 5.0 });
                let col =
                    if t <= norm + 1e-3 && !self.bipolar { alpha(pal.accent, 0.75) } else { alpha(pal.muted, 0.45) };
                painter.line_segment([center + d * a, center + d * b], Stroke::new(1.2_f32, col));
            }
        }

        // Sweet-spot notch: a short hand-scratched double line across the ring.
        if let Some(m) = self.mark {
            let a = START + SWEEP * m;
            let d = dir(a);
            let side = Vec2::new(d.y, -d.x) * (w * 0.45);
            let (a0, a1) = (ring_r - w * 1.6, ring_r + w + 9.0);
            for (k, off) in [(0.95, -1.0f32), (0.55, 1.0)] {
                painter.line_segment(
                    [center + d * a0 + side * off, center + d * a1 + side * off * 0.4],
                    Stroke::new(1.3_f32, alpha(pal.text, k)),
                );
            }
        }

        // Cap with soft shadow and a subtle dome.
        painter.circle_filled(center + Vec2::new(0.0, r * 0.12), r * 0.86, alpha(Color32::BLACK, 0.45));
        let light = mix(pal.cap, Color32::WHITE, 0.10);
        let dark = mix(pal.cap, Color32::BLACK, 0.25);
        if self.knurl {
            // Knurled skirt: a ring of fine grooves, then a polished, slightly smaller face.
            painter.circle_filled(center, r * 0.86, mix(pal.cap, Color32::BLACK, 0.35));
            let n = (r * 2.2) as usize;
            for i in 0..n {
                let a = i as f32 / n as f32 * 2.0 * PI;
                let d = Vec2::new(a.cos(), a.sin());
                let shade = 0.5 + 0.5 * (a + 0.8).sin();
                painter.line_segment(
                    [center + d * r * 0.70, center + d * r * 0.86],
                    Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.05 + 0.13 * shade)),
                );
            }
            paint::radial_circle(&painter, center, r * 0.68, light, dark, Vec2::new(-0.25, -0.4));
            // Polished bevel highlight.
            painter.circle_stroke(center, r * 0.68, Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.16)));
            painter.circle_stroke(center, r * 0.86, Stroke::new(1.0_f32, alpha(Color32::BLACK, 0.6)));
            // Concentric machining rings on the face.
            for k in 1..4 {
                painter.circle_stroke(
                    center,
                    r * 0.68 * k as f32 / 4.0,
                    Stroke::new(0.6_f32, alpha(Color32::WHITE, 0.025)),
                );
            }
        } else {
            paint::radial_circle(&painter, center, r * 0.82, light, dark, Vec2::new(-0.2, -0.35));
            painter.circle_stroke(center, r * 0.82, Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.08)));
        }
        // Pointer: contrasting short rounded line.
        let lum = pal.cap.r() as f32 * 0.3 + pal.cap.g() as f32 * 0.59 + pal.cap.b() as f32 * 0.11;
        let pointer = if self.knurl {
            pal.accent
        } else if lum > 128.0 {
            Color32::from_rgb(30, 30, 36)
        } else {
            pal.text
        };
        let d = dir(START + SWEEP * norm);
        let (p0, p1) = if self.knurl { (0.22, 0.62) } else { (0.36, 0.68) };
        painter.line_segment([center + d * r * p0, center + d * r * p1], Stroke::new((r * 0.08).max(2.0), pointer));

        // Label and value.
        let label = self.label.clone().unwrap_or_else(|| self.param.name().to_uppercase());
        let ly = center.y + ring_r + 14.0;
        painter.text(Pos2::new(center.x, ly), Align2::CENTER_CENTER, label, theme::label(12.5), pal.muted);
        let value = self.param.normalized_value_to_string(norm, true);
        painter.text(
            Pos2::new(center.x, ly + 16.0),
            Align2::CENTER_CENTER,
            value,
            theme::label(13.5),
            if hot { pal.accent } else { pal.text },
        );
        response.on_hover_text_at_pointer("Drag to turn · Shift for fine · double-click to reset")
    }
}

// ------------------------------------------------------------------------------------------------
// Pill switch

/// Two-option segmented switch for a two-state parameter: `left` is off/false, `right` is on/true.
pub struct PillSwitch<'a, P: Param> {
    param: &'a P,
    setter: &'a ParamSetter<'a>,
    left: &'a str,
    right: &'a str,
    pal: Palette,
    width: f32,
}

impl<'a, P: Param> PillSwitch<'a, P> {
    pub fn new(param: &'a P, setter: &'a ParamSetter<'a>, left: &'a str, right: &'a str, pal: &Palette) -> Self {
        Self { param, setter, left, right, pal: *pal, width: 132.0 }
    }
    pub fn width(mut self, w: f32) -> Self {
        self.width = w;
        self
    }
    pub fn size(&self) -> Vec2 {
        Vec2::new(self.width, 30.0)
    }
}

impl<P: Param> Widget for PillSwitch<'_, P> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(self.size(), Sense::click());
        let on = self.param.unmodulated_normalized_value() > 0.5;
        if response.clicked() {
            let right_half = response.interact_pointer_pos().is_some_and(|p| p.x > rect.center().x);
            let want = if response.interact_pointer_pos().is_some() { right_half } else { !on };
            if want != on {
                self.setter.begin_set_parameter(self.param);
                self.setter.set_parameter_normalized(self.param, if want { 1.0 } else { 0.0 });
                self.setter.end_set_parameter(self.param);
            }
        }
        let painter = ui.painter_at(rect.expand(8.0));
        let pal = &self.pal;
        let rad = rect.height() / 2.0;
        painter.rect_filled(rect, rad, alpha(Color32::BLACK, 0.35));
        painter.rect_stroke(rect, rad, Stroke::new(1.0_f32, alpha(pal.muted, 0.2)), egui::StrokeKind::Inside);
        let half = Vec2::new(rect.width() / 2.0, rect.height());
        let sel =
            if on { Rect::from_min_size(rect.center_top(), half) } else { Rect::from_min_size(rect.left_top(), half) };
        let sel = sel.shrink(3.0);
        paint::radial_glow(&painter, sel.center(), Vec2::new(sel.width() * 0.8, sel.height() * 1.4), pal.accent, 0.18);
        painter.rect_filled(sel, sel.height() / 2.0, pal.accent);
        let lum = pal.accent.r() as f32 * 0.3 + pal.accent.g() as f32 * 0.59 + pal.accent.b() as f32 * 0.11;
        let on_text = if lum > 150.0 { Color32::from_rgb(24, 24, 30) } else { Color32::WHITE };
        let f = theme::label(12.5);
        let lc = rect.left_center() + Vec2::new(rect.width() * 0.25, 0.0);
        let rc = rect.left_center() + Vec2::new(rect.width() * 0.75, 0.0);
        painter.text(lc, Align2::CENTER_CENTER, self.left, f.clone(), if on { pal.muted } else { on_text });
        painter.text(rc, Align2::CENTER_CENTER, self.right, f, if on { on_text } else { pal.muted });
        response.on_hover_text_at_pointer(self.param.name())
    }
}

// ------------------------------------------------------------------------------------------------
// Power button

/// Round power button for a bypass parameter: lit (engaged) when the parameter is `false`.
pub struct PowerButton<'a, P: Param> {
    param: &'a P,
    setter: &'a ParamSetter<'a>,
    pal: Palette,
    diameter: f32,
    /// Extra glow from the signal level, 0..1.
    pulse: f32,
}

impl<'a, P: Param> PowerButton<'a, P> {
    pub fn new(param: &'a P, setter: &'a ParamSetter<'a>, pal: &Palette) -> Self {
        Self { param, setter, pal: *pal, diameter: 64.0, pulse: 0.0 }
    }
    pub fn diameter(mut self, d: f32) -> Self {
        self.diameter = d;
        self
    }
    pub fn pulse(mut self, p: f32) -> Self {
        self.pulse = p.clamp(0.0, 1.0);
        self
    }
    pub fn size(&self) -> Vec2 {
        Vec2::new(self.diameter + 30.0, self.diameter + 34.0)
    }
}

impl<P: Param> Widget for PowerButton<'_, P> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(self.size(), Sense::click());
        if response.clicked() {
            let v = if self.param.unmodulated_normalized_value() > 0.5 { 0.0 } else { 1.0 };
            self.setter.begin_set_parameter(self.param);
            self.setter.set_parameter_normalized(self.param, v);
            self.setter.end_set_parameter(self.param);
        }
        let engaged = self.param.unmodulated_normalized_value() < 0.5;
        let painter = ui.painter_at(rect.expand(30.0));
        let pal = &self.pal;
        let r = self.diameter / 2.0;
        let c = Pos2::new(rect.center().x, rect.top() + 15.0 + r);
        let pressed = response.is_pointer_button_down_on();
        let col = if engaged { pal.accent } else { alpha(pal.muted, 0.6) };
        if engaged {
            paint::radial_glow(&painter, c, Vec2::splat(r * 2.0), pal.accent, 0.22 + 0.25 * self.pulse);
        }
        painter.circle_filled(c + Vec2::new(0.0, 4.0), r, alpha(Color32::BLACK, 0.5));
        let top = mix(pal.card_top, Color32::WHITE, if pressed { 0.0 } else { 0.06 });
        paint::radial_circle(&painter, c, r, top, pal.card_bottom, Vec2::new(-0.1, -0.5));
        painter.circle_stroke(c, r, Stroke::new(2.0_f32, col));
        // Power icon: open ring plus a vertical bar.
        let ir = r * 0.36;
        let icon = arc(c, ir, 0.22 * PI, 1.78 * PI);
        let s = Stroke::new(2.6_f32, col);
        painter.add(Shape::line(icon, s));
        painter.line_segment([c + Vec2::new(0.0, -ir * 1.25), c + Vec2::new(0.0, -ir * 0.2)], s);
        let txt = if engaged { "ON" } else { "BYPASS" };
        painter.text(Pos2::new(c.x, rect.bottom() - 8.0), Align2::CENTER_CENTER, txt, theme::label(12.0), col);
        response.on_hover_text_at_pointer("Click to switch on / bypass")
    }
}

// ------------------------------------------------------------------------------------------------
// Buttons and meters

/// Flat rounded button. Returns the click response.
pub fn button(ui: &mut Ui, rect: Rect, text: &str, pal: &Palette) -> Response {
    let response = ui.allocate_rect(rect, Sense::click());
    let painter = ui.painter_at(rect.expand(2.0));
    let hot = response.hovered();
    let down = response.is_pointer_button_down_on();
    let fill = if down {
        alpha(pal.accent, 0.35)
    } else if hot {
        alpha(pal.accent, 0.16)
    } else {
        alpha(Color32::WHITE, 0.08)
    };
    painter.rect_filled(rect, 8.0, fill);
    painter.rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0_f32, if hot { alpha(pal.accent, 0.7) } else { alpha(pal.muted, 0.25) }),
        egui::StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        theme::label(13.5),
        if hot { Color32::WHITE } else { pal.text },
    );
    response
}

/// Slim horizontal level meter, `level_db` in dBFS (-48..0).
pub fn meter_h(painter: &egui::Painter, rect: Rect, level_db: f32, pal: &Palette) {
    let rad = rect.height() / 2.0;
    painter.rect_filled(rect, rad, alpha(Color32::BLACK, 0.4));
    let norm = ((level_db + 48.0) / 48.0).clamp(0.0, 1.0);
    if norm > 0.0 {
        let w = (rect.width() * norm).max(rect.height());
        let filled = Rect::from_min_size(rect.left_top(), Vec2::new(w, rect.height()));
        // Gradient from accent to hot colour near 0 dB.
        let mut mesh = egui::epaint::Mesh::default();
        let hot = mix(pal.accent, pal.accent2, norm);
        mesh.colored_vertex(filled.left_top(), pal.accent);
        mesh.colored_vertex(filled.right_top(), hot);
        mesh.colored_vertex(filled.right_bottom(), hot);
        mesh.colored_vertex(filled.left_bottom(), pal.accent);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.with_clip_rect(filled).add(Shape::mesh(mesh));
    }
}
