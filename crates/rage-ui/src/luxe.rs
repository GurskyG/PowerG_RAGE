//! The Luxe look: studio-grade hardware for the premium series (Mirage, Contrail, Prism, Quadrant).
//!
//! Dark anodised faceplates with a brushed grain, champagne-gold hairline trim, hex screws,
//! widely spaced engraved lettering, glass displays and machined, knurled knobs. It builds on
//! [`crate::modern`]: the same [`Palette`] type, `RingKnob` (with `.knurl(true).ticks(11)`),
//! `PowerButton` and meters.
//!
//! ```ignore
//! let pal = luxe::LUXE;
//! let inner = luxe::faceplate(&painter, full, &pal, 7);
//! luxe::nameplate(&painter, pos, "MIRAGE", "STEREO DELAY · PHASE ENGINE", &pal);
//! let screen = luxe::screen(&painter, rect, &pal);
//! ```

use crate::modern::Palette;
use crate::paint::{self, rounded_gradient, rounded_points};
use crate::theme::{self, alpha, mix};
use nih_plug::prelude::{Param, ParamSetter};
use nih_plug_egui::egui::{
    self, epaint::Mesh, Align2, Color32, FontId, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2, Widget,
};
use rage_dsp::SampleTap;
use realfft::{RealFftPlanner, RealToComplex};
use std::f32::consts::TAU;
use std::sync::Arc;

/// Graphite and champagne gold.
pub const LUXE: Palette = Palette {
    bg_top: Color32::from_rgb(24, 23, 26),
    bg_bottom: Color32::from_rgb(7, 7, 9),
    card_top: Color32::from_rgb(44, 43, 47),
    card_bottom: Color32::from_rgb(25, 24, 28),
    border: Color32::from_rgba_premultiplied(30, 26, 18, 40),
    text: Color32::from_rgb(242, 234, 216),
    muted: Color32::from_rgb(156, 148, 134),
    accent: Color32::from_rgb(222, 184, 112),
    accent2: Color32::from_rgb(255, 226, 164),
    cap: Color32::from_rgb(58, 57, 62),
};

/// Champagne gold used for trim on every Luxe unit, whatever its accent.
pub const GOLD: Color32 = Color32::from_rgb(214, 178, 108);
pub const GOLD_LIGHT: Color32 = Color32::from_rgb(250, 226, 170);

/// The Luxe palette with a different accent colour.
pub const fn with_accent(accent: Color32, accent2: Color32) -> Palette {
    Palette { accent, accent2, ..LUXE }
}

// ------------------------------------------------------------------------------------------------
// Text

/// Text with extra letter spacing (tracking), the hallmark of high-end hardware lettering.
#[allow(clippy::too_many_arguments)]
pub fn spaced_text(
    painter: &Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    color: Color32,
    spacing: f32,
) -> Rect {
    let galleys: Vec<_> = text.chars().map(|c| painter.layout_no_wrap(c.to_string(), font.clone(), color)).collect();
    let width: f32 = galleys.iter().map(|g| g.size().x).sum::<f32>() + spacing * (galleys.len().max(1) - 1) as f32;
    let height = galleys.iter().map(|g| g.size().y).fold(0.0, f32::max);
    let rect = align.anchor_size(pos, Vec2::new(width, height));
    let mut x = rect.left();
    for g in galleys {
        let w = g.size().x;
        painter.galley(Pos2::new(x, rect.top()), g, color);
        x += w + spacing;
    }
    rect
}

/// Engraved, letter-spaced label: a dark cut with a light lower lip, like laser-etched anodising.
pub fn engraved(painter: &Painter, pos: Pos2, align: Align2, text: &str, size: f32, color: Color32, spacing: f32) {
    spaced_text(
        painter,
        pos + Vec2::new(0.0, 1.0),
        align,
        text,
        theme::label(size),
        alpha(Color32::WHITE, 0.10),
        spacing,
    );
    spaced_text(painter, pos, align, text, theme::label(size), color, spacing);
}

/// Product name and description: big tracked title with a soft gold glow, a tagline, and two gold
/// rules ending in small diamonds. Returns the title's rect.
pub fn nameplate(painter: &Painter, center: Pos2, title: &str, tagline: &str, pal: &Palette) -> Rect {
    let font = theme::label(34.0);
    // Glow.
    for (r, a) in [(3.0, 0.06), (1.8, 0.10)] {
        for i in 0..10 {
            let off = Vec2::angled(i as f32 / 10.0 * TAU) * r;
            spaced_text(painter, center + off, Align2::CENTER_CENTER, title, font.clone(), alpha(pal.accent, a), 9.0);
        }
    }
    spaced_text(
        painter,
        center + Vec2::new(0.0, 2.0),
        Align2::CENTER_CENTER,
        title,
        font.clone(),
        alpha(Color32::BLACK, 0.6),
        9.0,
    );
    let rect = spaced_text(painter, center, Align2::CENTER_CENTER, title, font, pal.text, 9.0);
    // Gold sheen over the top half of the letters.
    let sheen =
        painter.with_clip_rect(Rect::from_min_max(rect.left_top(), Pos2::new(rect.right(), rect.center().y - 2.0)));
    spaced_text(&sheen, center, Align2::CENTER_CENTER, title, theme::label(34.0), alpha(GOLD_LIGHT, 0.35), 9.0);

    let ty = rect.bottom() + 9.0;
    let tag = spaced_text(
        painter,
        Pos2::new(center.x, ty),
        Align2::CENTER_CENTER,
        tagline,
        theme::label(11.0),
        pal.muted,
        3.0,
    );
    let gap = 14.0;
    for (a, b) in [
        (Pos2::new(tag.left() - gap - 70.0, ty), Pos2::new(tag.left() - gap, ty)),
        (Pos2::new(tag.right() + gap, ty), Pos2::new(tag.right() + gap + 70.0, ty)),
    ] {
        gold_rule(painter, a, b);
    }
    rect
}

/// A thin gold rule that fades out at both ends, with a diamond at its centre.
pub fn gold_rule(painter: &Painter, a: Pos2, b: Pos2) {
    let mut mesh = Mesh::default();
    let n = Vec2::new(0.0, 0.6);
    let mid = a + (b - a) * 0.5;
    for (p, c) in [(a, alpha(GOLD, 0.0)), (mid, alpha(GOLD, 0.9)), (b, alpha(GOLD, 0.0))] {
        mesh.colored_vertex(p - n, c);
        mesh.colored_vertex(p + n, c);
    }
    for i in 0..2u32 {
        let k = i * 2;
        mesh.add_triangle(k, k + 1, k + 2);
        mesh.add_triangle(k + 1, k + 3, k + 2);
    }
    painter.add(Shape::mesh(mesh));
    diamond(painter, mid, 2.6, GOLD);
}

pub fn diamond(painter: &Painter, c: Pos2, r: f32, color: Color32) {
    painter.add(Shape::convex_polygon(
        vec![c + Vec2::new(0.0, -r), c + Vec2::new(r, 0.0), c + Vec2::new(0.0, r), c + Vec2::new(-r, 0.0)],
        color,
        Stroke::NONE,
    ));
}

// ------------------------------------------------------------------------------------------------
// Hardware

/// Black-oxide hex (socket-head) screw.
pub fn hex_screw(painter: &Painter, center: Pos2, radius: f32) {
    painter.circle_filled(center + Vec2::new(0.6, 1.2), radius + 0.5, alpha(Color32::BLACK, 0.7));
    paint::radial_circle(
        painter,
        center,
        radius,
        Color32::from_rgb(92, 90, 96),
        Color32::from_rgb(28, 27, 30),
        Vec2::new(-0.35, -0.45),
    );
    painter.circle_stroke(center, radius, Stroke::new(0.8_f32, alpha(GOLD, 0.35)));
    let pts: Vec<Pos2> = (0..6).map(|i| center + Vec2::angled(i as f32 / 6.0 * TAU + 0.3) * radius * 0.45).collect();
    painter.add(Shape::convex_polygon(pts, Color32::from_rgb(10, 10, 12), Stroke::NONE));
}

/// The full unit: window background, heavy shadow, anodised faceplate with brushed grain, a
/// polished outer chamfer, an inset gold hairline and four hex screws. Returns the usable area.
pub fn faceplate(painter: &Painter, full: Rect, pal: &Palette, seed: u32) -> Rect {
    paint::gradient_rect(painter, full, pal.bg_top, pal.bg_bottom);
    paint::radial_glow(
        painter,
        Pos2::new(full.center().x, full.top() + 10.0),
        Vec2::new(full.width() * 0.7, full.height() * 0.5),
        pal.accent,
        0.05,
    );
    let rect = full.shrink(12.0);
    let radius = 18.0;
    paint::shadow(painter, rect, radius, 14.0);
    // Polished chamfer: a lighter rim around the plate.
    rounded_gradient(painter, rect, radius, Color32::from_rgb(86, 84, 88), Color32::from_rgb(22, 21, 24));
    let plate = rect.shrink(2.0);
    rounded_gradient(painter, plate, radius - 2.0, pal.card_top, pal.card_bottom);
    let clip = painter.with_clip_rect(plate.shrink(6.0));
    paint::brushed(&clip, plate.shrink(6.0), 0.035, seed);
    // Soft top light and a vignette at the bottom.
    paint::radial_glow(
        painter,
        Pos2::new(plate.center().x, plate.top()),
        Vec2::new(plate.width() * 0.55, plate.height() * 0.45),
        Color32::WHITE,
        0.035,
    );
    // Gold hairline inset.
    let inset = plate.shrink(9.0);
    painter.add(Shape::closed_line(rounded_points(inset, radius - 8.0), Stroke::new(1.0_f32, alpha(GOLD, 0.45))));
    painter.add(Shape::closed_line(
        rounded_points(inset.translate(Vec2::new(0.0, 1.0)), radius - 8.0),
        Stroke::new(1.0_f32, alpha(Color32::BLACK, 0.35)),
    ));
    // Top-edge specular line.
    painter.line_segment(
        [rect.left_top() + Vec2::new(radius, 1.0), rect.right_top() + Vec2::new(-radius, 1.0)],
        Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.25)),
    );
    let m = 22.0;
    for c in [
        plate.left_top() + Vec2::new(m, m),
        plate.right_top() + Vec2::new(-m, m),
        plate.left_bottom() + Vec2::new(m, -m),
        plate.right_bottom() + Vec2::new(-m, -m),
    ] {
        hex_screw(painter, c, 5.0);
    }
    inset.shrink(8.0)
}

/// Recessed panel inside a faceplate, for grouping controls.
pub fn recess(painter: &Painter, rect: Rect, pal: &Palette) {
    painter.rect_filled(rect.translate(Vec2::new(0.0, 1.0)), 12.0, alpha(Color32::WHITE, 0.035));
    rounded_gradient(
        painter,
        rect,
        12.0,
        mix(pal.card_bottom, Color32::BLACK, 0.35),
        mix(pal.card_bottom, Color32::BLACK, 0.15),
    );
    painter.rect_stroke(rect, 12.0, Stroke::new(1.0_f32, alpha(Color32::BLACK, 0.5)), egui::StrokeKind::Inside);
}

/// Section heading for a recess: tracked gold caps with a small diamond.
pub fn section(painter: &Painter, pos: Pos2, text: &str, pal: &Palette) {
    diamond(painter, pos + Vec2::new(3.0, 0.0), 3.0, pal.accent);
    spaced_text(
        painter,
        pos + Vec2::new(12.0, 0.0),
        Align2::LEFT_CENTER,
        text,
        theme::label(11.5),
        alpha(pal.accent, 0.9),
        2.5,
    );
}

/// Glass display: deep tinted black with an inner shadow, faint scan grid and a top reflection.
/// Returns the drawable area.
pub fn screen(painter: &Painter, rect: Rect, pal: &Palette) -> Rect {
    // Bezel.
    painter.rect_filled(rect.expand(3.0), 12.0, Color32::from_rgb(10, 10, 12));
    painter.rect_stroke(rect.expand(3.0), 12.0, Stroke::new(1.0_f32, alpha(GOLD, 0.25)), egui::StrokeKind::Outside);
    let glass_top = mix(Color32::from_rgb(8, 10, 14), pal.accent, 0.04);
    let glass_bottom = mix(Color32::from_rgb(4, 5, 7), pal.accent, 0.02);
    rounded_gradient(painter, rect, 9.0, glass_top, glass_bottom);
    let clip = painter.with_clip_rect(rect.shrink(1.0));
    // Inner shadow.
    for i in 0..5 {
        let t = i as f32;
        clip.rect_stroke(
            rect.shrink(t),
            9.0,
            Stroke::new(1.0_f32, alpha(Color32::BLACK, 0.22 - 0.04 * t)),
            egui::StrokeKind::Inside,
        );
    }
    // Ambient glow from the display contents.
    paint::radial_glow(&clip, rect.center(), rect.size() * 0.6, pal.accent, 0.05);
    rect.shrink(8.0)
}

/// Glass reflection over a screen: call after drawing the screen contents.
pub fn glass(painter: &Painter, rect: Rect) {
    let clip = painter.with_clip_rect(rect);
    let mut mesh = Mesh::default();
    let h = rect.height() * 0.42;
    mesh.colored_vertex(rect.left_top(), alpha(Color32::WHITE, 0.06));
    mesh.colored_vertex(rect.right_top(), alpha(Color32::WHITE, 0.03));
    mesh.colored_vertex(Pos2::new(rect.right(), rect.top() + h * 0.4), alpha(Color32::WHITE, 0.0));
    mesh.colored_vertex(Pos2::new(rect.left(), rect.top() + h), alpha(Color32::WHITE, 0.0));
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    clip.add(Shape::mesh(mesh));
}

/// Line with a soft glow underneath, for traces on a screen.
pub fn glow_line(painter: &Painter, pts: Vec<Pos2>, color: Color32, width: f32) {
    painter.add(Shape::line(pts.clone(), Stroke::new(width * 5.0, alpha(color, 0.06))));
    painter.add(Shape::line(pts.clone(), Stroke::new(width * 2.5, alpha(color, 0.14))));
    painter.add(Shape::line(pts, Stroke::new(width, color)));
}

/// Area under a trace down to `base_y`, fading out downwards.
pub fn fill_under(painter: &Painter, pts: &[Pos2], base_y: f32, color: Color32, opacity: f32) {
    if pts.len() < 2 {
        return;
    }
    let mut mesh = Mesh::default();
    for p in pts {
        mesh.colored_vertex(*p, alpha(color, opacity));
        mesh.colored_vertex(Pos2::new(p.x, base_y), alpha(color, 0.0));
    }
    for i in 0..(pts.len() as u32 - 1) {
        let k = i * 2;
        mesh.add_triangle(k, k + 1, k + 2);
        mesh.add_triangle(k + 1, k + 3, k + 2);
    }
    painter.add(Shape::mesh(mesh));
}

/// Small round LED with glow.
pub fn led(painter: &Painter, center: Pos2, color: Color32, level: f32) {
    let level = level.clamp(0.0, 1.0);
    if level > 0.02 {
        paint::radial_glow(painter, center, Vec2::splat(12.0), color, 0.6 * level);
    }
    painter.circle_filled(center, 3.6, Color32::from_rgb(12, 12, 14));
    painter.circle_filled(center, 2.8, mix(alpha(color, 0.18), color, level));
    painter.circle_filled(center + Vec2::new(-0.8, -0.9), 0.9, alpha(Color32::WHITE, 0.25 + 0.5 * level));
}

/// Large numeric readout, e.g. a delay time, with a dim unit.
pub fn readout(painter: &Painter, pos: Pos2, align: Align2, value: &str, unit: &str, pal: &Palette) {
    let font = theme::label(30.0);
    let g = painter.layout_no_wrap(value.to_string(), font.clone(), pal.accent2);
    let u = painter.layout_no_wrap(unit.to_string(), theme::label(13.0), pal.muted);
    let w = g.size().x + 6.0 + u.size().x;
    let rect = align.anchor_size(pos, Vec2::new(w, g.size().y));
    // Smoked backing so the digits stay legible over graphs.
    painter.rect_filled(rect.expand2(Vec2::new(8.0, 2.0)), 8.0, alpha(Color32::BLACK, 0.55));
    paint::radial_glow(painter, rect.center(), rect.size() * 0.8, pal.accent, 0.08);
    painter.galley(rect.left_top(), g.clone(), pal.accent2);
    painter.galley(Pos2::new(rect.left() + g.size().x + 6.0, rect.bottom() - u.size().y - 5.0), u, pal.muted);
}

/// Stereo bar meter (vertical), levels linear peak.
pub fn meter_v(painter: &Painter, rect: Rect, level: f32, pal: &Palette) {
    painter.rect_filled(rect, 3.0, alpha(Color32::BLACK, 0.55));
    let db = rage_dsp::gain_to_db(level);
    let norm = ((db + 48.0) / 51.0).clamp(0.0, 1.0);
    let segs = 24;
    let seg_h = rect.height() / segs as f32;
    for i in 0..segs {
        let t = (i as f32 + 0.5) / segs as f32;
        let r = Rect::from_min_size(
            Pos2::new(rect.left() + 2.0, rect.bottom() - (i + 1) as f32 * seg_h + 1.0),
            Vec2::new(rect.width() - 4.0, seg_h - 2.0),
        );
        let col = if t > 0.93 {
            Color32::from_rgb(255, 90, 70)
        } else if t > 0.78 {
            pal.accent2
        } else {
            pal.accent
        };
        painter.rect_filled(r, 1.0, if t <= norm { col } else { alpha(col, 0.08) });
    }
}

// ------------------------------------------------------------------------------------------------
// Widgets

/// Rectangular latching button with an LED, for a two-state parameter (lit when `true`).
pub struct LedButton<'a, P: Param> {
    param: &'a P,
    setter: &'a ParamSetter<'a>,
    text: &'a str,
    pal: Palette,
    size: Vec2,
    color: Option<Color32>,
}

impl<'a, P: Param> LedButton<'a, P> {
    pub fn new(param: &'a P, setter: &'a ParamSetter<'a>, text: &'a str, pal: &Palette) -> Self {
        Self { param, setter, text, pal: *pal, size: Vec2::new(96.0, 28.0), color: None }
    }
    pub fn size(mut self, s: Vec2) -> Self {
        self.size = s;
        self
    }
    pub fn color(mut self, c: Color32) -> Self {
        self.color = Some(c);
        self
    }
    pub fn get_size(&self) -> Vec2 {
        self.size
    }
}

impl<P: Param> Widget for LedButton<'_, P> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(self.size, Sense::click());
        let on = self.param.unmodulated_normalized_value() > 0.5;
        if response.clicked() {
            self.setter.begin_set_parameter(self.param);
            self.setter.set_parameter_normalized(self.param, if on { 0.0 } else { 1.0 });
            self.setter.end_set_parameter(self.param);
        }
        let painter = ui.painter_at(rect.expand(12.0));
        let pal = &self.pal;
        let col = self.color.unwrap_or(pal.accent);
        let hot = response.hovered();
        let down = response.is_pointer_button_down_on();
        painter.rect_filled(rect.translate(Vec2::new(0.0, 2.0)), 7.0, alpha(Color32::BLACK, 0.5));
        let (top, bottom) = if down {
            (Color32::from_rgb(26, 25, 28), Color32::from_rgb(38, 37, 41))
        } else {
            (Color32::from_rgb(60, 59, 64), Color32::from_rgb(32, 31, 35))
        };
        rounded_gradient(&painter, rect, 7.0, top, bottom);
        painter.rect_stroke(
            rect,
            7.0,
            Stroke::new(
                1.0_f32,
                if on {
                    alpha(col, 0.55)
                } else if hot {
                    alpha(GOLD, 0.4)
                } else {
                    alpha(Color32::BLACK, 0.6)
                },
            ),
            egui::StrokeKind::Inside,
        );
        painter.line_segment(
            [rect.left_top() + Vec2::new(7.0, 1.0), rect.right_top() + Vec2::new(-7.0, 1.0)],
            Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.12)),
        );
        led(&painter, Pos2::new(rect.left() + 14.0, rect.center().y), col, if on { 1.0 } else { 0.0 });
        spaced_text(
            &painter,
            Pos2::new(rect.left() + 26.0 + (rect.width() - 30.0) / 2.0, rect.center().y),
            Align2::CENTER_CENTER,
            self.text,
            theme::label(11.5),
            if on { pal.text } else { pal.muted },
            1.5,
        );
        response.on_hover_text_at_pointer(self.param.name())
    }
}

/// Draggable dot on a graph controlling two parameters at once (e.g. an EQ band's frequency and
/// gain). `to_screen` maps plain values to a position, `from_screen` maps back.
pub struct XyNode<'a, X: Param, Y: Param> {
    pub x: &'a X,
    pub y: &'a Y,
    pub setter: &'a ParamSetter<'a>,
    pub color: Color32,
    pub label: &'a str,
    pub to_screen: &'a dyn Fn(f32, f32) -> Pos2,
    pub from_screen: &'a dyn Fn(Pos2) -> (f32, f32),
}

impl<X, Y> XyNode<'_, X, Y>
where
    X: Param<Plain = f32>,
    Y: Param<Plain = f32>,
{
    pub fn show(self, ui: &mut Ui, bounds: Rect) -> Response {
        let pos = (self.to_screen)(self.x.unmodulated_plain_value(), self.y.unmodulated_plain_value());
        let pos = Pos2::new(pos.x.clamp(bounds.left(), bounds.right()), pos.y.clamp(bounds.top(), bounds.bottom()));
        let hit = Rect::from_center_size(pos, Vec2::splat(22.0));
        let id = ui.id().with(("xy-node", self.label));
        let response = ui.interact(hit, id, Sense::click_and_drag());
        if response.drag_started() {
            self.setter.begin_set_parameter(self.x);
            self.setter.begin_set_parameter(self.y);
        }
        if response.dragged() {
            if let Some(p) = response.interact_pointer_pos() {
                let p = Pos2::new(p.x.clamp(bounds.left(), bounds.right()), p.y.clamp(bounds.top(), bounds.bottom()));
                let (xv, yv) = (self.from_screen)(p);
                self.setter.set_parameter(self.x, xv);
                self.setter.set_parameter(self.y, yv);
            }
        }
        if response.drag_stopped() {
            self.setter.end_set_parameter(self.x);
            self.setter.end_set_parameter(self.y);
        }
        if response.double_clicked() {
            // Double-click flattens the band (resets gain only).
            self.setter.begin_set_parameter(self.y);
            self.setter.set_parameter_normalized(self.y, self.y.default_normalized_value());
            self.setter.end_set_parameter(self.y);
        }
        let painter = ui.painter_at(bounds.expand(14.0));
        let hot = response.hovered() || response.dragged();
        paint::radial_glow(
            &painter,
            pos,
            Vec2::splat(if hot { 22.0 } else { 15.0 }),
            self.color,
            if hot { 0.5 } else { 0.3 },
        );
        painter.circle_filled(pos, 7.5, Color32::from_rgb(14, 14, 16));
        painter.circle_stroke(pos, 7.5, Stroke::new(2.0_f32, self.color));
        painter.text(pos, Align2::CENTER_CENTER, self.label, theme::label(10.5), self.color);
        response.on_hover_text_at_pointer("Drag: frequency and gain · double-click: flat")
    }
}

// ------------------------------------------------------------------------------------------------
// Graph helpers

/// Map a frequency to x on a log axis from `lo` to `hi` Hz.
pub fn freq_to_x(rect: Rect, f: f32, lo: f32, hi: f32) -> f32 {
    rect.left() + rect.width() * (f.max(1.0) / lo).ln() / (hi / lo).ln()
}

pub fn x_to_freq(rect: Rect, x: f32, lo: f32, hi: f32) -> f32 {
    lo * (hi / lo).powf(((x - rect.left()) / rect.width()).clamp(0.0, 1.0))
}

/// Frequency/dB grid with labels for an EQ or spectrum display.
pub fn freq_grid(painter: &Painter, rect: Rect, lo: f32, hi: f32, db_range: f32, pal: &Palette) {
    let faint = Stroke::new(1.0_f32, alpha(pal.muted, 0.07));
    let strong = Stroke::new(1.0_f32, alpha(pal.muted, 0.16));
    let mut decade = 10.0f32;
    while decade < hi {
        for k in 1..10 {
            let f = decade * k as f32;
            if f < lo || f > hi {
                continue;
            }
            let x = freq_to_x(rect, f, lo, hi);
            painter.line_segment(
                [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                if k == 1 { strong } else { faint },
            );
        }
        decade *= 10.0;
    }
    for f in [50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0] {
        if f < lo || f > hi {
            continue;
        }
        let label = if f >= 1000.0 { format!("{}k", f / 1000.0) } else { format!("{f}") };
        painter.text(
            Pos2::new(freq_to_x(rect, f, lo, hi), rect.bottom() - 4.0),
            Align2::CENTER_BOTTOM,
            label,
            theme::label(10.0),
            alpha(pal.muted, 0.7),
        );
    }
    let step = if db_range > 12.0 { 6.0 } else { 3.0 };
    // Only label the dB lines when there is room for the text.
    let label_db = rect.height() * 0.5 * step / db_range > 16.0;
    let mut db = -db_range;
    while db <= db_range + 0.01 {
        let y = rect.center().y - db / db_range * rect.height() * 0.5;
        painter.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            if db.abs() < 0.01 { Stroke::new(1.0_f32, alpha(pal.accent, 0.22)) } else { faint },
        );
        if label_db && db.abs() > 0.01 && db.abs() < db_range - 0.01 {
            painter.text(
                Pos2::new(rect.left() + 4.0, y),
                Align2::LEFT_CENTER,
                format!("{db:+.0}"),
                theme::label(9.5),
                alpha(pal.muted, 0.6),
            );
        }
        db += step;
    }
}

/// Real-time spectrum analyser fed from a [`SampleTap`]: Hann-windowed FFT, smoothed bars with a
/// slow fall. Keep one in the editor state; it allocates only when created.
pub struct Analyzer {
    fft: Arc<dyn RealToComplex<f32>>,
    input: Vec<f32>,
    window: Vec<f32>,
    spectrum: Vec<realfft::num_complex::Complex32>,
    scratch: Vec<realfft::num_complex::Complex32>,
    /// Smoothed level per bin, dB.
    pub db: Vec<f32>,
}

impl Analyzer {
    pub fn new(size: usize) -> Self {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(size);
        let window = (0..size).map(|i| 0.5 - 0.5 * (TAU * i as f32 / size as f32).cos()).collect();
        Self {
            input: vec![0.0; size],
            window,
            spectrum: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            db: vec![-120.0; size / 2 + 1],
            fft,
        }
    }

    /// Pull the latest samples and update the smoothed spectrum.
    pub fn update(&mut self, tap: &SampleTap) {
        tap.snapshot(&mut self.input);
        for (x, w) in self.input.iter_mut().zip(&self.window) {
            *x *= w;
        }
        if self.fft.process_with_scratch(&mut self.input, &mut self.spectrum, &mut self.scratch).is_err() {
            return;
        }
        let norm = 4.0 / self.input.len() as f32;
        for (d, c) in self.db.iter_mut().zip(&self.spectrum) {
            let v = rage_dsp::gain_to_db(c.norm() * norm);
            *d = if v > *d { *d + (v - *d) * 0.6 } else { (*d - 0.9).max(v) };
        }
    }

    /// Draw as a filled, glowing curve on a log axis. `floor_db` maps to the bottom of `rect`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, painter: &Painter, rect: Rect, sr: f32, lo: f32, hi: f32, floor_db: f32, color: Color32) {
        if self.db.iter().all(|&d| d < floor_db - 12.0) {
            return; // silence: draw nothing rather than a flat line
        }
        let n = self.input.len() as f32;
        let mut pts = Vec::with_capacity(160);
        let cols = 160;
        for i in 0..=cols {
            let x = rect.left() + rect.width() * i as f32 / cols as f32;
            if x_to_freq(rect, x, lo, hi) > sr * 0.5 {
                break;
            }
            let f0 = x_to_freq(rect, x - rect.width() / cols as f32 * 0.5, lo, hi);
            let f1 = x_to_freq(rect, x + rect.width() / cols as f32 * 0.5, lo, hi);
            let b0 = ((f0 / sr * n) as usize).clamp(1, self.db.len() - 1);
            let b1 = ((f1 / sr * n).ceil() as usize).clamp(b0 + 1, self.db.len());
            let db = self.db[b0..b1].iter().cloned().fold(-120.0, f32::max);
            // A gentle +3 dB/oct tilt so guitar spectra read evenly.
            let tilt = 3.0 * (x_to_freq(rect, x, lo, hi) / 1000.0).log2();
            let t = ((db + tilt - floor_db) / -floor_db).clamp(0.0, 1.0);
            pts.push(Pos2::new(x, rect.bottom() - t * rect.height()));
        }
        fill_under(painter, &pts, rect.bottom(), color, 0.22);
        painter.add(Shape::line(pts, Stroke::new(1.0_f32, alpha(color, 0.45))));
    }
}

/// Animated sine-ish wave inside `rect`, handy for LFO displays.
pub fn lfo_wave(painter: &Painter, rect: Rect, cycles: f32, phase: f32, depth: f32, color: Color32) {
    let pts: Vec<Pos2> = (0..=120)
        .map(|i| {
            let t = i as f32 / 120.0;
            let y = (TAU * (t * cycles + phase)).sin() * depth.clamp(0.0, 1.0);
            Pos2::new(rect.left() + t * rect.width(), rect.center().y - y * rect.height() * 0.45)
        })
        .collect();
    glow_line(painter, pts, color, 1.6);
}

/// Smooth arc helper (angles in radians, 0 = right, clockwise positive in screen space).
pub fn arc_points(center: Pos2, r: f32, from: f32, to: f32) -> Vec<Pos2> {
    let n = (((to - from).abs() * r) / 3.0).ceil().max(2.0) as usize;
    (0..=n).map(|i| center + Vec2::angled(from + (to - from) * i as f32 / n as f32) * r).collect()
}

// ------------------------------------------------------------------------------------------------
// Fader and selector

/// Vertical slide fader for a cut/boost parameter (graphic EQ band): a slotted track with a
/// centre detent line, a machined cap with a lit index line, and the value underneath.
/// Drag, Shift for fine, scroll, double-click to reset.
pub struct Fader<'a, P: Param> {
    param: &'a P,
    setter: &'a ParamSetter<'a>,
    label: &'a str,
    pal: Palette,
    size: Vec2,
}

impl<'a, P: Param> Fader<'a, P> {
    pub fn new(param: &'a P, setter: &'a ParamSetter<'a>, label: &'a str, pal: &Palette) -> Self {
        Self { param, setter, label, pal: *pal, size: Vec2::new(44.0, 170.0) }
    }
    pub fn size(mut self, s: Vec2) -> Self {
        self.size = s;
        self
    }
    pub fn get_size(&self) -> Vec2 {
        self.size
    }
}

impl<P: Param> Widget for Fader<'_, P> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(self.size, Sense::click_and_drag());
        // Vertical drags only: map the track height to the full range.
        let speed = 1.0 / (rect.height() - 60.0).max(40.0);
        crate::widgets::handle_param_input(ui, &response, self.param, self.setter, speed);
        let painter = ui.painter_at(rect.expand(10.0));
        let pal = &self.pal;
        let norm = self.param.unmodulated_normalized_value();
        let hot = response.hovered() || response.dragged();

        let top = rect.top() + 14.0;
        let bottom = rect.bottom() - 40.0;
        let cx = rect.center().x;
        // Scale marks.
        for i in 0..=8 {
            let y = top + (bottom - top) * i as f32 / 8.0;
            let w = if i == 4 {
                13.0
            } else if i % 2 == 0 {
                9.0
            } else {
                6.0
            };
            let col = if i == 4 { alpha(pal.accent, 0.6) } else { alpha(pal.muted, 0.35) };
            painter.line_segment([Pos2::new(cx - 9.0 - w, y), Pos2::new(cx - 9.0, y)], Stroke::new(1.0_f32, col));
            painter.line_segment([Pos2::new(cx + 9.0, y), Pos2::new(cx + 9.0 + w, y)], Stroke::new(1.0_f32, col));
        }
        // Slot.
        let slot = Rect::from_min_max(Pos2::new(cx - 2.5, top - 4.0), Pos2::new(cx + 2.5, bottom + 4.0));
        painter.rect_filled(slot, 2.5, Color32::from_rgb(5, 5, 7));
        painter.rect_stroke(slot, 2.5, Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.06)), egui::StrokeKind::Outside);
        // Lit section from centre to the cap.
        let y = bottom - (bottom - top) * norm;
        let mid = (top + bottom) / 2.0;
        let lit = Rect::from_min_max(Pos2::new(cx - 1.5, y.min(mid)), Pos2::new(cx + 1.5, y.max(mid)));
        paint::radial_glow(&painter, lit.center(), Vec2::new(8.0, lit.height() * 0.7 + 4.0), pal.accent, 0.25);
        painter.rect_filled(lit, 1.5, pal.accent);
        // Cap.
        let cap = Rect::from_center_size(Pos2::new(cx, y), Vec2::new(28.0, 17.0));
        painter.rect_filled(cap.translate(Vec2::new(0.0, 3.0)), 4.0, alpha(Color32::BLACK, 0.55));
        rounded_gradient(&painter, cap, 4.0, Color32::from_rgb(92, 90, 96), Color32::from_rgb(34, 33, 37));
        for k in [-4.0, 4.0] {
            painter.line_segment(
                [Pos2::new(cap.left() + 4.0, cap.center().y + k), Pos2::new(cap.right() - 4.0, cap.center().y + k)],
                Stroke::new(1.0_f32, alpha(Color32::BLACK, 0.35)),
            );
        }
        painter.line_segment(
            [Pos2::new(cap.left() + 3.0, cap.center().y), Pos2::new(cap.right() - 3.0, cap.center().y)],
            Stroke::new(2.0_f32, if hot { pal.accent2 } else { pal.accent }),
        );
        painter.rect_stroke(
            cap,
            4.0,
            Stroke::new(1.0_f32, if hot { alpha(GOLD, 0.6) } else { alpha(Color32::BLACK, 0.6) }),
            egui::StrokeKind::Inside,
        );
        // Label and value.
        painter.text(
            Pos2::new(cx, rect.bottom() - 26.0),
            Align2::CENTER_CENTER,
            self.label,
            theme::label(11.5),
            pal.muted,
        );
        painter.text(
            Pos2::new(cx, rect.bottom() - 10.0),
            Align2::CENTER_CENTER,
            self.param.normalized_value_to_string(norm, false),
            theme::label(12.0),
            if hot { pal.accent } else { pal.text },
        );
        response.on_hover_text_at_pointer(self.param.name())
    }
}

/// Segmented selector for a stepped parameter (enum or bool): one LED cell per option, `labels`
/// in parameter order. Click a cell to select it.
pub struct Selector<'a, P: Param> {
    param: &'a P,
    setter: &'a ParamSetter<'a>,
    labels: &'a [&'a str],
    pal: Palette,
    size: Vec2,
}

impl<'a, P: Param> Selector<'a, P> {
    pub fn new(param: &'a P, setter: &'a ParamSetter<'a>, labels: &'a [&'a str], pal: &Palette) -> Self {
        Self { param, setter, labels, pal: *pal, size: Vec2::new(60.0 * labels.len() as f32, 28.0) }
    }
    pub fn size(mut self, s: Vec2) -> Self {
        self.size = s;
        self
    }
    pub fn get_size(&self) -> Vec2 {
        self.size
    }
}

impl<P: Param> Widget for Selector<'_, P> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(self.size, Sense::click());
        let n = self.labels.len().max(1);
        let steps = (n - 1).max(1) as f32;
        let current = (self.param.unmodulated_normalized_value() * steps).round() as usize;
        let cell_w = rect.width() / n as f32;
        if response.clicked() {
            if let Some(p) = response.interact_pointer_pos() {
                let i = (((p.x - rect.left()) / cell_w) as usize).min(n - 1);
                if i != current {
                    self.setter.begin_set_parameter(self.param);
                    self.setter.set_parameter_normalized(self.param, i as f32 / steps);
                    self.setter.end_set_parameter(self.param);
                }
            }
        }
        let painter = ui.painter_at(rect.expand(10.0));
        let pal = &self.pal;
        painter.rect_filled(rect.translate(Vec2::new(0.0, 2.0)), 7.0, alpha(Color32::BLACK, 0.5));
        rounded_gradient(&painter, rect, 7.0, Color32::from_rgb(20, 20, 23), Color32::from_rgb(30, 29, 33));
        painter.rect_stroke(rect, 7.0, Stroke::new(1.0_f32, alpha(Color32::BLACK, 0.6)), egui::StrokeKind::Inside);
        for (i, label) in self.labels.iter().enumerate() {
            let cell = Rect::from_min_size(
                Pos2::new(rect.left() + cell_w * i as f32, rect.top()),
                Vec2::new(cell_w, rect.height()),
            );
            let on = i == current;
            if on {
                let inner = cell.shrink(3.0);
                rounded_gradient(&painter, inner, 5.0, Color32::from_rgb(64, 62, 68), Color32::from_rgb(38, 37, 41));
                painter.rect_stroke(inner, 5.0, Stroke::new(1.0_f32, alpha(pal.accent, 0.5)), egui::StrokeKind::Inside);
            } else if i > 0 && i != current + 1 {
                painter.line_segment(
                    [Pos2::new(cell.left(), cell.top() + 7.0), Pos2::new(cell.left(), cell.bottom() - 7.0)],
                    Stroke::new(1.0_f32, alpha(pal.muted, 0.18)),
                );
            }
            led(&painter, Pos2::new(cell.left() + 11.0, cell.center().y), pal.accent, if on { 1.0 } else { 0.0 });
            painter.text(
                Pos2::new(cell.center().x + 5.0, cell.center().y),
                Align2::CENTER_CENTER,
                *label,
                theme::label(11.5),
                if on { pal.text } else { pal.muted },
            );
        }
        response.on_hover_text_at_pointer(self.param.name())
    }
}
