//! Background painters: enclosures, amp heads, textures, glowing text.

use crate::theme::{self, alpha, mix};
use nih_plug_egui::egui::{epaint::Mesh, Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use std::f32::consts::{PI, TAU};

/// Tiny deterministic random generator for textures (same pattern every frame).
pub struct Lcg(u32);

impl Lcg {
    pub fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(747796405).wrapping_add(2891336453))
    }
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
}

/// Points around a rounded rectangle, clockwise.
pub fn rounded_points(rect: Rect, radius: f32) -> Vec<Pos2> {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let seg = 8;
    let corners = [
        (Pos2::new(rect.right() - r, rect.top() + r), -PI / 2.0),
        (Pos2::new(rect.right() - r, rect.bottom() - r), 0.0),
        (Pos2::new(rect.left() + r, rect.bottom() - r), PI / 2.0),
        (Pos2::new(rect.left() + r, rect.top() + r), PI),
    ];
    let mut pts = Vec::with_capacity(4 * (seg + 1));
    for (c, start) in corners {
        for i in 0..=seg {
            let a = start + (i as f32 / seg as f32) * PI / 2.0;
            pts.push(c + Vec2::new(a.cos(), a.sin()) * r);
        }
    }
    pts
}

/// Rounded rectangle filled with a vertical gradient.
pub fn rounded_gradient(painter: &Painter, rect: Rect, radius: f32, top: Color32, bottom: Color32) {
    let pts = rounded_points(rect, radius);
    let mut mesh = Mesh::default();
    let center = rect.center();
    let col = |p: Pos2| mix(top, bottom, (p.y - rect.top()) / rect.height());
    mesh.colored_vertex(center, col(center));
    for p in &pts {
        mesh.colored_vertex(*p, col(*p));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(Shape::mesh(mesh));
}

/// Rectangle with a vertical gradient (no rounding).
pub fn gradient_rect(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

/// Filled circle with a radial gradient from `inner` (centre) to `outer` (edge), lit from `light`
/// (an offset in -1..1 units of the radius).
pub fn radial_circle(painter: &Painter, center: Pos2, radius: f32, inner: Color32, outer: Color32, light: Vec2) {
    let seg = 48;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center + light * radius, inner);
    for i in 0..seg {
        let a = i as f32 / seg as f32 * TAU;
        mesh.colored_vertex(center + Vec2::new(a.cos(), a.sin()) * radius, outer);
    }
    for i in 0..seg as u32 {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % seg as u32);
    }
    painter.add(Shape::mesh(mesh));
}

/// Brushed-metal texture over `rect`: long, fine horizontal grain with a few brighter streaks.
pub fn brushed(painter: &Painter, rect: Rect, strength: f32, seed: u32) {
    let mut rng = Lcg::new(seed);
    let mut y = rect.top();
    while y < rect.bottom() {
        let a = rng.next();
        let c = if a > 0.5 {
            alpha(Color32::WHITE, strength * 0.35 * (a - 0.5))
        } else {
            alpha(Color32::BLACK, strength * 0.6 * (0.5 - a))
        };
        painter.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], Stroke::new(1.0_f32, c));
        // Occasional short, brighter streak.
        if rng.next() > 0.93 {
            let x0 = rect.left() + rng.next() * rect.width();
            let len = rect.width() * (0.05 + 0.15 * rng.next());
            painter.line_segment(
                [Pos2::new(x0, y), Pos2::new((x0 + len).min(rect.right()), y)],
                Stroke::new(1.0_f32, alpha(Color32::WHITE, strength * 0.4)),
            );
        }
        y += 1.0 + rng.next();
    }
}

/// Soft elliptical glow: `color` at the centre fading to transparent at the edge.
pub fn radial_glow(painter: &Painter, center: Pos2, radius: Vec2, color: Color32, opacity: f32) {
    let seg = 64;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, alpha(color, opacity));
    // Two rings so the falloff is smooth rather than linear.
    for (scale, a) in [(0.55, 0.45), (1.0, 0.0)] {
        for i in 0..seg {
            let ang = i as f32 / seg as f32 * TAU;
            let p = center + Vec2::new(ang.cos() * radius.x, ang.sin() * radius.y) * scale;
            mesh.colored_vertex(p, alpha(color, a * opacity));
        }
    }
    let s = seg as u32;
    for i in 0..s {
        let j = (i + 1) % s;
        mesh.add_triangle(0, 1 + i, 1 + j);
        mesh.add_triangle(1 + i, 1 + s + i, 1 + s + j);
        mesh.add_triangle(1 + i, 1 + s + j, 1 + j);
    }
    painter.add(Shape::mesh(mesh));
}

/// Speckled vinyl covering, like tolex on an amp.
pub fn tolex(painter: &Painter, rect: Rect, seed: u32) {
    tolex_colored(painter, rect, Color32::from_rgb(16, 15, 17), seed);
}

/// Tolex in any colour.
pub fn tolex_colored(painter: &Painter, rect: Rect, base: Color32, seed: u32) {
    painter.rect_filled(rect, 10.0, base);
    let mut rng = Lcg::new(seed);
    let count = (rect.area() / 18.0) as usize;
    for _ in 0..count {
        let p = Pos2::new(rect.left() + rng.next() * rect.width(), rect.top() + rng.next() * rect.height());
        let v = rng.next();
        let c = if v > 0.5 { alpha(Color32::WHITE, 0.05 * v) } else { alpha(Color32::BLACK, 0.5 * v) };
        painter.circle_filled(p, 0.6 + rng.next(), c);
    }
}

/// Woven speaker-grille pattern.
pub fn grille(painter: &Painter, rect: Rect, base: Color32, thread: Color32) {
    painter.rect_filled(rect, 4.0, base);
    let painter = painter.with_clip_rect(rect);
    let step = 5.0;
    let mut x = rect.left() - rect.height();
    while x < rect.right() {
        painter.line_segment(
            [Pos2::new(x, rect.bottom()), Pos2::new(x + rect.height(), rect.top())],
            Stroke::new(1.2_f32, thread),
        );
        painter.line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x + rect.height(), rect.bottom())],
            Stroke::new(0.8_f32, alpha(thread, 0.5)),
        );
        x += step;
    }
}

/// Cross-head screw.
pub fn screw(painter: &Painter, center: Pos2, radius: f32, angle: f32) {
    painter.circle_filled(center + Vec2::new(0.8, 1.2), radius, alpha(Color32::BLACK, 0.6));
    radial_circle(painter, center, radius, theme::CHROME, theme::GUNMETAL, Vec2::new(-0.35, -0.35));
    let d = Vec2::angled(angle) * radius * 0.7;
    let d2 = Vec2::angled(angle + PI / 2.0) * radius * 0.7;
    let s = Stroke::new(radius * 0.28, alpha(Color32::BLACK, 0.75));
    painter.line_segment([center - d, center + d], s);
    painter.line_segment([center - d2, center + d2], s);
}

/// Text with a soft glow behind it, for logos and lit panels.
#[allow(clippy::too_many_arguments)]
pub fn glow_text(
    painter: &Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    color: Color32,
    glow: Color32,
    spread: f32,
) {
    let rings = [(spread, 0.10), (spread * 0.6, 0.16), (spread * 0.3, 0.26)];
    for (r, a) in rings {
        for i in 0..12 {
            let ang = i as f32 / 12.0 * TAU;
            painter.text(pos + Vec2::angled(ang) * r, align, text, font.clone(), alpha(glow, a));
        }
    }
    painter.text(pos + Vec2::new(1.5, 2.0), align, text, font.clone(), alpha(Color32::BLACK, 0.5));
    painter.text(pos, align, text, font, color);
}

/// Embossed (engraved) text, for printed labels on metal.
pub fn engraved_text(painter: &Painter, pos: Pos2, align: Align2, text: &str, font: FontId, color: Color32) {
    painter.text(pos + Vec2::new(0.0, 1.0), align, text, font.clone(), alpha(Color32::WHITE, 0.25));
    painter.text(pos, align, text, font, color);
}

/// Soft drop shadow under a rounded shape.
pub fn shadow(painter: &Painter, rect: Rect, radius: f32, size: f32) {
    for i in 0..8 {
        let t = i as f32 / 8.0;
        let r = rect.expand(size * (1.0 - t)).translate(Vec2::new(0.0, size * 0.5));
        painter.rect_filled(r, radius + size * (1.0 - t), alpha(Color32::BLACK, 0.06 + 0.05 * t));
    }
}

/// A full pedal enclosure: shadow, gradient body, brushed texture, bevel and four screws.
/// Returns the inner area you can draw graphics on.
pub fn pedal_enclosure(painter: &Painter, rect: Rect, top: Color32, bottom: Color32, seed: u32) -> Rect {
    shadow(painter, rect, 22.0, 14.0);
    rounded_gradient(painter, rect, 22.0, top, bottom);
    brushed(&painter.with_clip_rect(rect.shrink(8.0)), rect.shrink(8.0), 0.10, seed);
    // Bevel: light top edge, dark bottom edge.
    let pts = rounded_points(rect.shrink(1.5), 21.0);
    painter.add(Shape::closed_line(pts, Stroke::new(2.0_f32, alpha(Color32::WHITE, 0.12))));
    let pts = rounded_points(rect.shrink(4.0), 19.0);
    painter.add(Shape::closed_line(pts, Stroke::new(1.0_f32, alpha(Color32::BLACK, 0.45))));
    let m = 16.0;
    for (i, c) in [
        rect.left_top() + Vec2::new(m, m),
        rect.right_top() + Vec2::new(-m, m),
        rect.left_bottom() + Vec2::new(m, -m),
        rect.right_bottom() + Vec2::new(-m, -m),
    ]
    .into_iter()
    .enumerate()
    {
        screw(painter, c, 5.5, 0.4 + i as f32 * 0.9);
    }
    rect.shrink(18.0)
}

/// Colours for [`amp_head_styled`].
#[derive(Clone, Copy, Debug)]
pub struct AmpStyle {
    pub tolex: Color32,
    pub piping: Color32,
    pub plate_top: Color32,
    pub plate_bottom: Color32,
    pub brushed: f32,
}

impl Default for AmpStyle {
    /// Black tolex, chrome piping, dark brushed steel: the RAGE look.
    fn default() -> Self {
        Self {
            tolex: Color32::from_rgb(16, 15, 17),
            piping: theme::STEEL,
            plate_top: Color32::from_rgb(58, 60, 66),
            plate_bottom: Color32::from_rgb(22, 22, 26),
            brushed: 0.14,
        }
    }
}

/// Amp head: tolex box, chrome piping and a brushed-steel faceplate. Returns the faceplate rect.
pub fn amp_head(painter: &Painter, rect: Rect, seed: u32) -> Rect {
    amp_head_styled(painter, rect, seed, AmpStyle::default())
}

/// Amp head in custom colours. Returns the faceplate rect.
pub fn amp_head_styled(painter: &Painter, rect: Rect, seed: u32, style: AmpStyle) -> Rect {
    shadow(painter, rect, 14.0, 18.0);
    tolex_colored(painter, rect, style.tolex, seed);
    let face = rect.shrink2(Vec2::new(26.0, 22.0));
    let kind = nih_plug_egui::egui::StrokeKind::Middle;
    painter.rect_stroke(face.expand(5.0), 8.0, Stroke::new(3.0_f32, style.piping), kind);
    painter.rect_stroke(face.expand(6.5), 9.0, Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.35)), kind);
    rounded_gradient(painter, face, 6.0, style.plate_top, style.plate_bottom);
    brushed(&painter.with_clip_rect(face), face, style.brushed, seed ^ 0x55);
    face
}

/// Jagged claw-mark graphic (three slashes) for pedal art.
pub fn claw_marks(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    for k in -1..=1 {
        let off = Vec2::new(k as f32 * size * 0.28, k as f32 * size * 0.05);
        let mut pts = Vec::new();
        let n = 16;
        for i in 0..=n {
            let t = i as f32 / n as f32;
            let p = center + off + Vec2::new(-size * 0.25 + t * size * 0.5, -size * 0.5 + t * size);
            pts.push(p + Vec2::new((t * PI).sin() * size * 0.08, 0.0));
        }
        // Taper: draw progressively thinner segments.
        for w in 0..n {
            let t = w as f32 / n as f32;
            let width = size * 0.07 * (t * PI).sin().max(0.08);
            painter.line_segment([pts[w], pts[w + 1]], Stroke::new(width, color));
        }
    }
}

/// Crescent moon: a disc of radius `r` at `center` with a disc of radius `bite_r` at
/// `center + bite_offset` cut out of it. `bite_offset` must be shorter than `bite_r`.
pub fn crescent(painter: &Painter, center: Pos2, r: f32, bite_offset: Vec2, bite_r: f32, color: Color32) {
    let seg = 96;
    let mut mesh = Mesh::default();
    let mut prev: Option<(u32, u32)> = None;
    for i in 0..=seg {
        let ang = i as f32 / seg as f32 * TAU;
        let u = Vec2::angled(ang);
        // Where the ray from the centre leaves the bite circle.
        let b = u.dot(bite_offset);
        let disc = b * b - bite_offset.length_sq() + bite_r * bite_r;
        let s = if disc >= 0.0 { b + disc.sqrt() } else { 0.0 };
        if s < r {
            let a = mesh.vertices.len() as u32;
            mesh.colored_vertex(center + u * s.max(0.0), color);
            mesh.colored_vertex(center + u * r, color);
            if let Some((p0, p1)) = prev {
                mesh.add_triangle(p0, p1, a);
                mesh.add_triangle(p1, a + 1, a);
            }
            prev = Some((a, a + 1));
        } else {
            prev = None;
        }
    }
    painter.add(Shape::mesh(mesh));
}
