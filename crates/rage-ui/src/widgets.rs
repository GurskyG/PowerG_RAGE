//! Parameter-aware widgets. Each one talks to NIH-plug through `ParamSetter`, so host automation,
//! undo and parameter gestures work out of the box.
//!
//! Controls: drag up/down (or left/right) to turn, Shift+drag for fine control, scroll wheel,
//! double-click to reset to default.

use crate::paint::{self, radial_circle};
use crate::theme::{self, alpha, mix};
use nih_plug::prelude::{Param, ParamSetter};
use nih_plug_egui::egui::{self, Align2, Color32, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2, Widget};
use std::f32::consts::PI;

/// Knob sweep: 270 degrees, from 7 o'clock to 5 o'clock.
const START: f32 = -0.75 * PI;
const SWEEP: f32 = 1.5 * PI;

fn angle_for(norm: f32) -> f32 {
    START + SWEEP * norm.clamp(0.0, 1.0)
}

/// Unit vector for a knob angle (0 = straight up, clockwise positive).
fn dir(angle: f32) -> Vec2 {
    Vec2::new(angle.sin(), -angle.cos())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KnobStyle {
    /// Knurled metal cap with a glowing ring. For pedals.
    Pedal,
    /// Black skirt with numbers and a bone-coloured pointer. For amps.
    ChickenHead,
    /// Small knob for secondary controls.
    Mini,
    /// Vintage cream knob with a printed 1..10 scale. For the "Velvet" family.
    Cream,
}

pub struct Knob<'a, P: Param> {
    param: &'a P,
    setter: &'a ParamSetter<'a>,
    diameter: f32,
    style: KnobStyle,
    label: Option<String>,
    accent: Color32,
    label_color: Color32,
}

impl<'a, P: Param> Knob<'a, P> {
    pub fn new(param: &'a P, setter: &'a ParamSetter<'a>) -> Self {
        Self {
            param,
            setter,
            diameter: 64.0,
            style: KnobStyle::Pedal,
            label: None,
            accent: theme::RAGE_RED,
            label_color: theme::BONE,
        }
    }
    pub fn diameter(mut self, d: f32) -> Self {
        self.diameter = d;
        self
    }
    pub fn style(mut self, s: KnobStyle) -> Self {
        self.style = s;
        self
    }
    /// Text under the knob. Defaults to the parameter name in capitals.
    pub fn label(mut self, l: impl Into<String>) -> Self {
        self.label = Some(l.into());
        self
    }
    /// Glow colour of the value ring.
    pub fn accent(mut self, c: Color32) -> Self {
        self.accent = c;
        self
    }
    pub fn label_color(mut self, c: Color32) -> Self {
        self.label_color = c;
        self
    }

    /// Size the widget allocates: the knob plus room for the label.
    pub fn size(&self) -> Vec2 {
        Vec2::new(self.diameter * 1.45, self.diameter * 1.45 + 22.0)
    }

    fn set_normalized(&self, v: f32) {
        self.setter.set_parameter_normalized(self.param, v.clamp(0.0, 1.0));
    }
}

/// Shared drag/scroll/double-click handling for anything that maps to one parameter.
pub(crate) fn handle_param_input<P: Param>(ui: &Ui, response: &Response, param: &P, setter: &ParamSetter, speed: f32) {
    let id = response.id.with("drag-value");
    if response.drag_started() {
        setter.begin_set_parameter(param);
        ui.memory_mut(|m| m.data.insert_temp(id, param.unmodulated_normalized_value()));
    }
    if response.dragged() {
        let d = response.drag_delta();
        let fine = ui.input(|i| i.modifiers.shift);
        let delta = (-d.y + d.x) * if fine { speed * 0.15 } else { speed };
        let mut v: f32 = ui.memory(|m| m.data.get_temp(id)).unwrap_or_else(|| param.unmodulated_normalized_value());
        v = (v + delta).clamp(0.0, 1.0);
        ui.memory_mut(|m| m.data.insert_temp(id, v));
        setter.set_parameter_normalized(param, v);
    }
    if response.drag_stopped() {
        setter.end_set_parameter(param);
    }
    if response.double_clicked() {
        setter.begin_set_parameter(param);
        setter.set_parameter_normalized(param, param.default_normalized_value());
        setter.end_set_parameter(param);
    }
    if response.hovered() {
        let scroll = ui.input(|i| i.raw_scroll_delta.y);
        if scroll.abs() > 0.0 {
            let step = param.step_count().map_or(0.01, |s| 1.0 / s as f32) * scroll.signum();
            setter.begin_set_parameter(param);
            setter.set_parameter_normalized(param, (param.unmodulated_normalized_value() + step).clamp(0.0, 1.0));
            setter.end_set_parameter(param);
        }
    }
}

impl<P: Param> Widget for Knob<'_, P> {
    fn ui(self, ui: &mut Ui) -> Response {
        let size = self.size();
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        handle_param_input(ui, &response, self.param, self.setter, 0.005);
        let _ = Self::set_normalized; // keep helper available for custom widgets

        let painter = ui.painter_at(rect.expand(8.0));
        let center = Pos2::new(rect.center().x, rect.top() + size.x / 2.0);
        let r = self.diameter / 2.0;
        let norm = self.param.unmodulated_normalized_value();
        let mod_norm = self.param.modulated_normalized_value();
        let active = response.dragged() || response.hovered();

        match self.style {
            KnobStyle::Pedal | KnobStyle::Mini => {
                draw_pedal_knob(&painter, center, r, norm, mod_norm, self.accent, active)
            }
            KnobStyle::ChickenHead => draw_chicken_head(&painter, center, r, norm, self.accent, active),
            KnobStyle::Cream => draw_cream(&painter, center, r, norm, self.accent, self.label_color, active),
        }

        // Label, or the live value while interacting.
        let text_pos = Pos2::new(center.x, rect.bottom() - 9.0);
        let font = theme::label(if self.style == KnobStyle::Mini { 12.0 } else { 14.5 });
        if active {
            let value = self.param.normalized_value_to_string(norm, true);
            painter.text(text_pos, Align2::CENTER_CENTER, value, font, mix(self.accent, Color32::WHITE, 0.55));
        } else {
            let label = self.label.clone().unwrap_or_else(|| self.param.name().to_uppercase());
            paint::engraved_text(&painter, text_pos, Align2::CENTER_CENTER, &label, font, self.label_color);
        }
        response.on_hover_text_at_pointer(format!(
            "{}: {}\nDrag to turn, Shift for fine, double-click to reset",
            self.param.name(),
            self.param.normalized_value_to_string(norm, true)
        ))
    }
}

fn arc_points(center: Pos2, r: f32, from: f32, to: f32) -> Vec<Pos2> {
    let n = ((to - from).abs() / 0.05).ceil().max(2.0) as usize;
    (0..=n).map(|i| center + dir(from + (to - from) * i as f32 / n as f32) * r).collect()
}

fn draw_pedal_knob(
    painter: &egui::Painter,
    center: Pos2,
    r: f32,
    norm: f32,
    mod_norm: f32,
    accent: Color32,
    active: bool,
) {
    let ring_r = r * 1.22;
    // Dark track.
    painter.add(Shape::line(
        arc_points(center, ring_r, START, START + SWEEP),
        Stroke::new(r * 0.12, alpha(Color32::BLACK, 0.65)),
    ));
    // Glowing value arc (wide faint pass + bright core).
    let a = angle_for(norm);
    if norm > 0.002 {
        let pts = arc_points(center, ring_r, START, a);
        painter.add(Shape::line(pts.clone(), Stroke::new(r * 0.30, alpha(accent, if active { 0.28 } else { 0.18 }))));
        painter.add(Shape::line(pts.clone(), Stroke::new(r * 0.13, accent)));
        painter.add(Shape::line(pts, Stroke::new(r * 0.04, mix(accent, Color32::WHITE, 0.6))));
    }
    if (mod_norm - norm).abs() > 0.002 {
        painter.circle_filled(center + dir(angle_for(mod_norm)) * ring_r, r * 0.08, theme::HOT_YELLOW);
    }

    // Shadow, knurled skirt, cap.
    painter.circle_filled(center + Vec2::new(r * 0.06, r * 0.12), r * 1.02, alpha(Color32::BLACK, 0.55));
    radial_circle(
        painter,
        center,
        r,
        Color32::from_rgb(60, 60, 66),
        Color32::from_rgb(14, 14, 16),
        Vec2::new(-0.3, -0.4),
    );
    for i in 0..36 {
        let ang = i as f32 / 36.0 * 2.0 * PI;
        let d = dir(ang);
        painter.line_segment(
            [center + d * r * 0.84, center + d * r * 0.99],
            Stroke::new(1.2_f32, alpha(Color32::WHITE, 0.10)),
        );
    }
    radial_circle(painter, center, r * 0.72, theme::CHROME, Color32::from_rgb(70, 72, 80), Vec2::new(-0.35, -0.45));
    painter.circle_stroke(center, r * 0.72, Stroke::new(1.0_f32, alpha(Color32::BLACK, 0.6)));
    // Specular highlight.
    painter.circle_filled(center + Vec2::new(-r * 0.22, -r * 0.26), r * 0.16, alpha(Color32::WHITE, 0.35));
    // Indicator.
    let d = dir(a);
    painter.line_segment([center + d * r * 0.18, center + d * r * 0.92], Stroke::new(r * 0.11, Color32::BLACK));
    painter.line_segment([center + d * r * 0.22, center + d * r * 0.9], Stroke::new(r * 0.06, Color32::WHITE));
}

fn draw_chicken_head(painter: &egui::Painter, center: Pos2, r: f32, norm: f32, accent: Color32, active: bool) {
    // Printed scale 0..10 around the knob.
    for i in 0..=10 {
        let t = i as f32 / 10.0;
        let ang = angle_for(t);
        let d = dir(ang);
        let lit = t <= norm + 1e-4;
        let c = if lit { mix(accent, Color32::WHITE, 0.25) } else { alpha(theme::BONE, 0.55) };
        painter.line_segment([center + d * r * 1.08, center + d * r * 1.2], Stroke::new(1.6_f32, c));
        if i % 2 == 0 {
            painter.text(center + d * r * 1.38, Align2::CENTER_CENTER, i.to_string(), theme::label(r * 0.32), c);
        }
    }
    if active {
        painter.circle_filled(center, r * 1.05, alpha(accent, 0.12));
    }
    // Skirt.
    painter.circle_filled(center + Vec2::new(r * 0.05, r * 0.14), r, alpha(Color32::BLACK, 0.6));
    radial_circle(
        painter,
        center,
        r * 0.95,
        Color32::from_rgb(48, 46, 46),
        Color32::from_rgb(8, 8, 8),
        Vec2::new(-0.3, -0.4),
    );
    painter.circle_stroke(center, r * 0.95, Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.12)));

    // Pointer: elongated chicken-head shape.
    let a = angle_for(norm);
    let d = dir(a);
    let side = Vec2::new(-d.y, d.x);
    let tip = center + d * r * 1.02;
    let tail = center - d * r * 0.55;
    let body = vec![
        tip,
        center + d * r * 0.25 + side * r * 0.24,
        center - d * r * 0.2 + side * r * 0.36,
        tail + side * r * 0.22,
        tail - side * r * 0.22,
        center - d * r * 0.2 - side * r * 0.36,
        center + d * r * 0.25 - side * r * 0.24,
    ];
    let shadow: Vec<Pos2> = body.iter().map(|p| *p + Vec2::new(1.5, 3.0)).collect();
    painter.add(Shape::convex_polygon(shadow, alpha(Color32::BLACK, 0.55), Stroke::NONE));
    painter.add(Shape::convex_polygon(
        body,
        Color32::from_rgb(30, 29, 30),
        Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.18)),
    ));
    // Bone line on the pointer.
    painter.line_segment([center + d * r * 0.05, tip - d * r * 0.06], Stroke::new(r * 0.08, theme::BONE));
    radial_circle(painter, center, r * 0.18, theme::STEEL, Color32::from_rgb(20, 20, 22), Vec2::new(-0.3, -0.3));
}

fn draw_cream(painter: &egui::Painter, center: Pos2, r: f32, norm: f32, accent: Color32, print: Color32, active: bool) {
    // Printed scale 1..10 with dots between.
    for i in 0..=18 {
        let t = i as f32 / 18.0;
        let d = dir(angle_for(t));
        let lit = t <= norm + 1e-4;
        let c = if lit { mix(accent, Color32::WHITE, 0.3) } else { alpha(print, 0.6) };
        if i % 2 == 0 {
            painter.text(
                center + d * r * 1.42,
                Align2::CENTER_CENTER,
                (i / 2 + 1).to_string(),
                theme::label(r * 0.3),
                c,
            );
        } else {
            painter.circle_filled(center + d * r * 1.38, r * 0.04, c);
        }
    }
    if active {
        painter.circle_filled(center, r * 1.15, alpha(accent, 0.14));
    }
    // Soft shadow, ridged skirt, domed cream cap.
    painter.circle_filled(center + Vec2::new(r * 0.06, r * 0.16), r * 1.04, alpha(Color32::BLACK, 0.5));
    radial_circle(
        painter,
        center,
        r,
        Color32::from_rgb(226, 214, 186),
        Color32::from_rgb(150, 136, 108),
        Vec2::new(-0.3, -0.4),
    );
    for i in 0..40 {
        let d = dir(i as f32 / 40.0 * 2.0 * PI);
        painter
            .line_segment([center + d * r * 0.86, center + d * r], Stroke::new(1.0_f32, alpha(Color32::BLACK, 0.18)));
    }
    radial_circle(
        painter,
        center,
        r * 0.78,
        Color32::from_rgb(255, 250, 236),
        Color32::from_rgb(214, 200, 170),
        Vec2::new(-0.35, -0.45),
    );
    painter.circle_stroke(center, r * 0.78, Stroke::new(1.0_f32, alpha(Color32::BLACK, 0.2)));
    painter.circle_filled(center + Vec2::new(-r * 0.25, -r * 0.3), r * 0.2, alpha(Color32::WHITE, 0.45));
    // Dark pointer line.
    let d = dir(angle_for(norm));
    painter.line_segment(
        [center + d * r * 0.2, center + d * r * 0.95],
        Stroke::new(r * 0.09, Color32::from_rgb(40, 34, 30)),
    );
}

/// Chrome stomp switch that toggles a `BoolParam` (or anything with two states).
pub struct Footswitch<'a, P: Param> {
    param: &'a P,
    setter: &'a ParamSetter<'a>,
    diameter: f32,
}

impl<'a, P: Param> Footswitch<'a, P> {
    pub fn new(param: &'a P, setter: &'a ParamSetter<'a>) -> Self {
        Self { param, setter, diameter: 62.0 }
    }
    pub fn diameter(mut self, d: f32) -> Self {
        self.diameter = d;
        self
    }
}

impl<P: Param> Widget for Footswitch<'_, P> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(self.diameter + 12.0), Sense::click());
        if response.clicked() {
            let v = if self.param.unmodulated_normalized_value() > 0.5 { 0.0 } else { 1.0 };
            self.setter.begin_set_parameter(self.param);
            self.setter.set_parameter_normalized(self.param, v);
            self.setter.end_set_parameter(self.param);
        }
        let painter = ui.painter_at(rect.expand(6.0));
        let c = rect.center();
        let r = self.diameter / 2.0;
        let pressed = response.is_pointer_button_down_on();
        painter.circle_filled(c + Vec2::new(0.0, 4.0), r + 3.0, alpha(Color32::BLACK, 0.6));
        // Hex nut.
        let nut: Vec<Pos2> = (0..6).map(|i| c + Vec2::angled(i as f32 * PI / 3.0 + PI / 6.0) * r).collect();
        painter.add(Shape::convex_polygon(
            nut,
            Color32::from_rgb(120, 124, 132),
            Stroke::new(1.0_f32, alpha(Color32::BLACK, 0.5)),
        ));
        radial_circle(
            &painter,
            c,
            r * 0.8,
            Color32::from_rgb(170, 174, 182),
            Color32::from_rgb(70, 72, 78),
            Vec2::new(-0.3, -0.3),
        );
        let cap_r = if pressed { r * 0.58 } else { r * 0.62 };
        let off = if pressed { Vec2::new(0.0, 1.5) } else { Vec2::ZERO };
        radial_circle(&painter, c + off, cap_r, theme::CHROME, Color32::from_rgb(96, 98, 106), Vec2::new(-0.4, -0.5));
        painter.circle_stroke(c + off, cap_r * 0.7, Stroke::new(1.0_f32, alpha(Color32::BLACK, 0.25)));
        painter.circle_filled(
            c + off + Vec2::new(-cap_r * 0.3, -cap_r * 0.35),
            cap_r * 0.22,
            alpha(Color32::WHITE, 0.5),
        );
        response.on_hover_text_at_pointer("Click to stomp")
    }
}

/// Small bat-handle toggle switch for a two-state parameter, with labels above (on) and below (off).
pub struct ToggleSwitch<'a, P: Param> {
    param: &'a P,
    setter: &'a ParamSetter<'a>,
    on_label: &'a str,
    off_label: &'a str,
}

impl<'a, P: Param> ToggleSwitch<'a, P> {
    pub fn new(param: &'a P, setter: &'a ParamSetter<'a>, on_label: &'a str, off_label: &'a str) -> Self {
        Self { param, setter, on_label, off_label }
    }
}

impl<P: Param> Widget for ToggleSwitch<'_, P> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(Vec2::new(48.0, 86.0), Sense::click());
        let on = self.param.unmodulated_normalized_value() > 0.5;
        if response.clicked() {
            self.setter.begin_set_parameter(self.param);
            self.setter.set_parameter_normalized(self.param, if on { 0.0 } else { 1.0 });
            self.setter.end_set_parameter(self.param);
        }
        let painter = ui.painter_at(rect.expand(4.0));
        let c = rect.center();
        let lab = theme::label(12.0);
        let on_col = if on { theme::HOT_YELLOW } else { alpha(theme::BONE, 0.5) };
        let off_col = if !on { theme::BONE } else { alpha(theme::BONE, 0.5) };
        painter.text(Pos2::new(c.x, rect.top() + 7.0), Align2::CENTER_CENTER, self.on_label, lab.clone(), on_col);
        painter.text(Pos2::new(c.x, rect.bottom() - 7.0), Align2::CENTER_CENTER, self.off_label, lab, off_col);
        radial_circle(&painter, c, 13.0, theme::CHROME, Color32::from_rgb(60, 62, 70), Vec2::new(-0.3, -0.4));
        painter.circle_filled(c, 7.0, Color32::from_rgb(30, 30, 34));
        let tip = c + Vec2::new(0.0, if on { -24.0 } else { 24.0 });
        painter.line_segment(
            [c + Vec2::new(1.5, 2.0), tip + Vec2::new(1.5, 2.0)],
            Stroke::new(7.0_f32, alpha(Color32::BLACK, 0.5)),
        );
        painter.line_segment([c, tip], Stroke::new(6.0_f32, theme::STEEL));
        painter.line_segment([c, tip], Stroke::new(2.0_f32, alpha(Color32::WHITE, 0.5)));
        radial_circle(&painter, tip, 5.0, theme::CHROME, theme::GUNMETAL, Vec2::new(-0.3, -0.3));
        response.on_hover_text_at_pointer(self.param.name())
    }
}

/// Draw a glowing LED. `level` 0 (off) .. 1 (fully lit).
pub fn led(painter: &egui::Painter, center: Pos2, radius: f32, color: Color32, level: f32) {
    let level = level.clamp(0.0, 1.0);
    if level > 0.01 {
        for i in 0..6 {
            let t = i as f32 / 6.0;
            painter.circle_filled(center, radius * (4.0 - 3.0 * t), alpha(color, 0.05 * level));
        }
    }
    painter.circle_filled(center, radius + 2.0, Color32::from_rgb(20, 20, 22));
    painter.circle_stroke(center, radius + 2.0, Stroke::new(1.0_f32, theme::STEEL));
    let dark = mix(color, Color32::BLACK, 0.8);
    radial_circle(
        painter,
        center,
        radius,
        mix(dark, mix(color, Color32::WHITE, 0.6), level),
        mix(dark, color, level),
        Vec2::new(-0.3, -0.35),
    );
}

/// A red "jewel" pilot lamp like on a classic amp.
pub fn jewel(painter: &egui::Painter, center: Pos2, radius: f32, color: Color32) {
    for i in 0..8 {
        let t = i as f32 / 8.0;
        painter.circle_filled(center, radius * (3.2 - 2.2 * t), alpha(color, 0.05));
    }
    painter.circle_filled(center, radius + 4.0, theme::STEEL);
    painter.circle_stroke(center, radius + 4.0, Stroke::new(1.0_f32, alpha(Color32::BLACK, 0.6)));
    radial_circle(
        painter,
        center,
        radius,
        mix(color, Color32::WHITE, 0.55),
        mix(color, Color32::BLACK, 0.3),
        Vec2::new(-0.25, -0.3),
    );
    for i in 0..6 {
        let a = i as f32 / 6.0 * 2.0 * PI;
        let d = Vec2::angled(a) * radius * 0.6;
        painter.line_segment([center, center + d], Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.25)));
    }
}

/// Vertical segmented LED meter. `level_db` is peak level in dBFS.
pub fn meter(painter: &egui::Painter, rect: Rect, level_db: f32) {
    painter.rect_filled(rect, 3.0, Color32::from_rgb(8, 8, 10));
    let segs = 16;
    let gap = 2.0;
    let h = (rect.height() - gap * (segs as f32 + 1.0)) / segs as f32;
    let norm = ((level_db + 48.0) / 48.0).clamp(0.0, 1.0);
    for i in 0..segs {
        let t = (i as f32 + 0.5) / segs as f32;
        let y = rect.bottom() - gap - (i as f32 + 1.0) * (h + gap) + gap;
        let r = Rect::from_min_size(Pos2::new(rect.left() + gap, y), Vec2::new(rect.width() - 2.0 * gap, h));
        let col = if t > 0.88 {
            theme::RAGE_RED
        } else if t > 0.7 {
            theme::HOT_YELLOW
        } else {
            theme::TOXIC
        };
        let lit = t <= norm;
        painter.rect_filled(r, 1.0, if lit { col } else { mix(col, Color32::BLACK, 0.85) });
    }
}

/// Flat engraved button for things like "LOAD IR". Returns the click response.
pub fn plate_button(ui: &mut Ui, rect: Rect, text: &str) -> Response {
    let response = ui.allocate_rect(rect, Sense::click());
    let painter = ui.painter_at(rect.expand(2.0));
    let hot = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let top = if pressed { Color32::from_rgb(22, 22, 26) } else { Color32::from_rgb(70, 72, 80) };
    let bottom = if pressed { Color32::from_rgb(50, 50, 56) } else { Color32::from_rgb(28, 28, 32) };
    paint::rounded_gradient(&painter, rect, 4.0, top, bottom);
    painter.rect_stroke(
        rect,
        4.0,
        Stroke::new(1.0_f32, if hot { theme::RAGE_RED } else { alpha(Color32::BLACK, 0.8) }),
        egui::StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        theme::label(13.0),
        if hot { Color32::WHITE } else { theme::BONE },
    );
    response
}
