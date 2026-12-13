//! The vintage combo look: pebble-grain tolex, basket-weave grille with piping, a black control
//! panel with silk-screened labels, numbered skirt knobs with polished caps, chrome mini toggles,
//! white-capped EQ sliders, red jewel LEDs and chrome script nameplates.
//!
//! Textures (tolex, grille) are generated once and cached in the egui context, so painting a full
//! cabinet costs a handful of meshes per frame.

use crate::paint::{self, radial_circle};
use crate::theme::{self, alpha, mix};
use nih_plug::prelude::{Param, ParamSetter};
use nih_plug_egui::egui::{
    self, epaint::Mesh, epaint::TextShape, epaint::Vertex, Align2, Color32, ColorImage, FontId, Id, Painter, Pos2,
    Rect, Response, Sense, Shape, Stroke, TextureHandle, TextureId, TextureOptions, Ui, Vec2, Widget,
};
use std::f32::consts::{PI, TAU};

/// Silk-screen white.
pub const SILK: Color32 = Color32::from_rgb(232, 230, 224);
/// Thin section outlines on the panel.
pub const OUTLINE: Color32 = Color32::from_rgb(120, 120, 124);
pub const LED_RED: Color32 = Color32::from_rgb(255, 40, 32);

// ------------------------------------------------------------------------------------------------
// Textures

#[derive(Clone)]
struct ComboTextures {
    tolex: TextureHandle,
    grille: TextureHandle,
}

fn textures(ctx: &egui::Context) -> ComboTextures {
    let id = Id::new("rage_ui::combo::textures");
    if let Some(t) = ctx.data(|d| d.get_temp::<ComboTextures>(id)) {
        return t;
    }
    let t = ComboTextures {
        tolex: ctx.load_texture("combo-tolex", tolex_image(256, 7), TextureOptions::LINEAR_REPEAT),
        grille: ctx.load_texture("combo-grille", grille_image(), TextureOptions::LINEAR_REPEAT),
    };
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// Tileable pebble-grain vinyl: random rounded bumps, lit from the top left.
fn tolex_image(n: usize, seed: u32) -> ColorImage {
    let mut h = vec![0.0f32; n * n];
    let mut rng = paint::Lcg::new(seed);
    for _ in 0..(n * n / 9) {
        let (cx, cy) = (rng.next() * n as f32, rng.next() * n as f32);
        let r = 1.6 + rng.next() * 2.6;
        let amp = 0.5 + rng.next() * 0.5;
        let ri = r.ceil() as i32;
        for dy in -ri..=ri {
            for dx in -ri..=ri {
                let d2 = (dx * dx + dy * dy) as f32 / (r * r);
                if d2 < 1.0 {
                    let x = (cx as i32 + dx).rem_euclid(n as i32) as usize;
                    let y = (cy as i32 + dy).rem_euclid(n as i32) as usize;
                    let v = amp * (1.0 - d2).sqrt();
                    if v > h[y * n + x] {
                        h[y * n + x] = v;
                    }
                }
            }
        }
    }
    let at = |x: i32, y: i32| h[(y.rem_euclid(n as i32) as usize) * n + x.rem_euclid(n as i32) as usize];
    let mut px = Vec::with_capacity(n * n);
    for y in 0..n as i32 {
        for x in 0..n as i32 {
            let dx = at(x + 1, y) - at(x - 1, y);
            let dy = at(x, y + 1) - at(x, y - 1);
            let light = (-dx * 0.55 - dy * 0.75).clamp(-1.0, 1.0);
            let crease = if at(x, y) < 0.05 { -6.0 } else { 0.0 };
            let v = (22.0 + light * 16.0 + at(x, y) * 5.0 + crease).clamp(0.0, 255.0) as u8;
            px.push(Color32::from_rgb(v, v, v.saturating_add(2)));
        }
    }
    ColorImage { size: [n, n], pixels: px }
}

/// Tileable basket weave: pairs of strands alternating horizontal and vertical, each strand
/// rounded by a soft highlight, with dark gaps between.
fn grille_image() -> ColorImage {
    let cell = 12usize;
    let n = cell * 2;
    let strands = 3usize;
    let sw = cell as f32 / strands as f32;
    let mut px = Vec::with_capacity(n * n);
    for y in 0..n {
        for x in 0..n {
            let (cx, cy) = (x / cell, y / cell);
            let horizontal = (cx + cy) % 2 == 0;
            let (along, across) = if horizontal { (x % cell, y % cell) } else { (y % cell, x % cell) };
            let t = (across as f32 + 0.5) % sw / sw; // 0..1 across one strand
            let round = (t * PI).sin();
            // Strands dip under the neighbouring cell at their ends.
            let a = (along as f32 + 0.5) / cell as f32;
            let dip = (a * PI).sin().powf(0.35);
            let v = 8.0 + 92.0 * round.powf(1.4) * dip;
            let v = v as u8;
            px.push(Color32::from_rgb(v, v, v.saturating_add(3)));
        }
    }
    ColorImage { size: [n, n], pixels: px }
}

/// A rounded rectangle filled with a repeating texture. `texel` is the on-screen size of one
/// texture tile in points.
fn textured_rounded(painter: &Painter, rect: Rect, radius: f32, tex: TextureId, texel: f32, tint: Color32) {
    let pts = paint::rounded_points(rect, radius);
    let mut mesh = Mesh::with_texture(tex);
    let uv = |p: Pos2| Pos2::new((p.x - rect.left()) / texel, (p.y - rect.top()) / texel);
    let c = rect.center();
    mesh.vertices.push(Vertex { pos: c, uv: uv(c), color: tint });
    for p in &pts {
        mesh.vertices.push(Vertex { pos: *p, uv: uv(*p), color: tint });
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(Shape::mesh(mesh));
}

/// Tolex-covered panel.
pub fn tolex(ui: &Ui, painter: &Painter, rect: Rect, radius: f32, tint: Color32) {
    let t = textures(ui.ctx());
    textured_rounded(painter, rect, radius, t.tolex.id(), 128.0, tint);
}

/// Basket-weave grille cloth with soft shading from the speakers behind it.
pub fn grille(ui: &Ui, painter: &Painter, rect: Rect, speakers: &[(Pos2, f32)]) {
    let t = textures(ui.ctx());
    textured_rounded(painter, rect, 6.0, t.grille.id(), 16.0, Color32::from_gray(255));
    let clip = painter.with_clip_rect(rect);
    // Speaker cones faintly visible through the cloth.
    for &(c, r) in speakers {
        for i in 0..14 {
            let k = i as f32 / 13.0;
            clip.circle_stroke(c, r * (1.0 - 0.6 * k), Stroke::new(r * 0.05, alpha(Color32::BLACK, 0.03)));
        }
        clip.circle_stroke(c, r, Stroke::new(3.0_f32, alpha(Color32::BLACK, 0.10)));
        clip.circle_filled(c, r * 0.18, alpha(Color32::BLACK, 0.12));
    }
    // Light falloff: brighter at the top, shadow under the control panel.
    paint::radial_glow(
        &clip,
        Pos2::new(rect.center().x, rect.top()),
        rect.size() * Vec2::new(0.8, 0.6),
        Color32::WHITE,
        0.05,
    );
    for i in 0..10 {
        let y = rect.top() + i as f32 * 2.0;
        clip.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            Stroke::new(2.0_f32, alpha(Color32::BLACK, 0.28 * (1.0 - i as f32 / 10.0))),
        );
    }
}

/// Cream piping around a grille.
pub fn piping(painter: &Painter, rect: Rect, radius: f32) {
    let pts = paint::rounded_points(rect, radius);
    painter.add(Shape::closed_line(pts.clone(), Stroke::new(5.0_f32, alpha(Color32::BLACK, 0.5))));
    painter.add(Shape::closed_line(pts.clone(), Stroke::new(3.2_f32, Color32::from_rgb(214, 210, 198))));
    let hi: Vec<Pos2> = pts.iter().map(|p| *p + Vec2::new(-0.5, -0.8)).collect();
    painter.add(Shape::closed_line(hi, Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.55))));
}

/// Leather strap handle with chrome end caps, `rect` spans the caps.
pub fn handle(painter: &Painter, rect: Rect) {
    let cap_w = 46.0;
    for x in [rect.left(), rect.right() - cap_w] {
        let cap = Rect::from_min_size(Pos2::new(x, rect.bottom() - 16.0), Vec2::new(cap_w, 16.0));
        painter.rect_filled(cap.translate(Vec2::new(0.0, 3.0)), 3.0, alpha(Color32::BLACK, 0.5));
        paint::rounded_gradient(painter, cap, 3.0, Color32::from_rgb(232, 234, 238), Color32::from_rgb(110, 112, 118));
        for k in [0.3, 0.7] {
            paint::screw(painter, Pos2::new(cap.left() + cap.width() * k, cap.center().y), 3.0, 0.6);
        }
    }
    // Strap: an arch of thick rounded line.
    let (a, b) = (
        Pos2::new(rect.left() + cap_w * 0.7, rect.bottom() - 10.0),
        Pos2::new(rect.right() - cap_w * 0.7, rect.bottom() - 10.0),
    );
    let n = 40;
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let x = a.x + (b.x - a.x) * t;
            let y = a.y - (rect.height() - 12.0) * (PI * t).sin().powf(0.7);
            Pos2::new(x, y)
        })
        .collect();
    let sh: Vec<Pos2> = pts.iter().map(|p| *p + Vec2::new(3.0, 6.0)).collect();
    painter.add(Shape::line(sh, Stroke::new(11.0_f32, alpha(Color32::BLACK, 0.35))));
    painter.add(Shape::line(pts.clone(), Stroke::new(11.0_f32, Color32::from_rgb(14, 14, 16))));
    let hi: Vec<Pos2> = pts.iter().map(|p| *p + Vec2::new(0.0, -3.0)).collect();
    painter.add(Shape::line(hi, Stroke::new(2.0_f32, alpha(Color32::WHITE, 0.12))));
}

/// Small chrome corner protector.
pub fn corner(painter: &Painter, at: Pos2, flip_x: bool) {
    let s = if flip_x { -1.0 } else { 1.0 };
    let r = Rect::from_center_size(at + Vec2::new(10.0 * s, 6.0), Vec2::new(26.0, 14.0));
    painter.rect_filled(r.translate(Vec2::new(0.0, 2.0)), 4.0, alpha(Color32::BLACK, 0.5));
    paint::rounded_gradient(painter, r, 4.0, Color32::from_rgb(220, 222, 226), Color32::from_rgb(96, 98, 104));
    paint::screw(painter, r.center(), 2.6, 0.3);
}

/// Matte black control panel with a slight sheen, sunk into the tolex.
pub fn panel(painter: &Painter, rect: Rect) {
    painter.rect_filled(rect.expand(3.0), 4.0, Color32::from_rgb(6, 6, 7));
    paint::rounded_gradient(painter, rect, 3.0, Color32::from_rgb(24, 24, 26), Color32::from_rgb(12, 12, 13));
    paint::radial_glow(
        painter,
        Pos2::new(rect.center().x, rect.top()),
        Vec2::new(rect.width() * 0.6, rect.height()),
        Color32::WHITE,
        0.03,
    );
    painter.line_segment(
        [rect.left_bottom() + Vec2::new(4.0, 2.0), rect.right_bottom() + Vec2::new(-4.0, 2.0)],
        Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.08)),
    );
}

/// Thin silk-screened section box.
pub fn section_box(painter: &Painter, rect: Rect) {
    painter.rect_stroke(rect, 5.0, Stroke::new(1.2_f32, alpha(OUTLINE, 0.9)), egui::StrokeKind::Inside);
}

/// Silk-screen label.
pub fn silk(painter: &Painter, pos: Pos2, align: Align2, text: &str, size: f32) {
    painter.text(pos, align, text, silk_font(size), SILK);
}

pub fn silk_font(size: f32) -> FontId {
    theme::label(size)
}

/// Round red jewel LED.
pub fn red_led(painter: &Painter, c: Pos2, level: f32) {
    let level = level.clamp(0.0, 1.0);
    if level > 0.02 {
        paint::radial_glow(painter, c, Vec2::splat(22.0), LED_RED, 0.55 * level);
    }
    painter.circle_filled(c, 6.0, Color32::from_rgb(26, 24, 26));
    painter.circle_stroke(c, 6.0, Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.15)));
    radial_circle(
        painter,
        c,
        4.6,
        mix(Color32::from_rgb(90, 14, 12), Color32::from_rgb(255, 140, 120), level),
        mix(Color32::from_rgb(50, 6, 6), LED_RED, level),
        Vec2::new(-0.3, -0.35),
    );
    painter.circle_filled(c + Vec2::new(-1.4, -1.6), 1.3, alpha(Color32::WHITE, 0.3 + 0.5 * level));
}

/// 1/4" jack socket with a chrome nut.
pub fn jack(painter: &Painter, c: Pos2, r: f32) {
    painter.circle_filled(c + Vec2::new(1.0, 2.0), r * 1.05, alpha(Color32::BLACK, 0.6));
    let n = 6;
    let hex: Vec<Pos2> = (0..n).map(|i| c + Vec2::angled(i as f32 / n as f32 * TAU + 0.3) * r).collect();
    painter.add(Shape::convex_polygon(
        hex,
        Color32::from_rgb(70, 72, 76),
        Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.25)),
    ));
    radial_circle(
        painter,
        c,
        r * 0.72,
        Color32::from_rgb(200, 202, 208),
        Color32::from_rgb(80, 82, 88),
        Vec2::new(-0.3, -0.4),
    );
    painter.circle_filled(c, r * 0.36, Color32::from_rgb(4, 4, 5));
}

/// Chrome script nameplate (our own logo), e.g. at the bottom corner of the grille.
pub fn script_badge(painter: &Painter, pos: Pos2, align: Align2, text: &str, size: f32) {
    let font = theme::script(size);
    painter.text(pos + Vec2::new(2.0, 3.0), align, text, font.clone(), alpha(Color32::BLACK, 0.7));
    painter.text(pos + Vec2::new(0.0, 1.0), align, text, font.clone(), Color32::from_rgb(70, 72, 78));
    let rect = painter.text(pos, align, text, font.clone(), Color32::from_rgb(196, 198, 204));
    // Bright upper half for a chrome sheen.
    let top = painter.with_clip_rect(Rect::from_min_max(rect.left_top(), Pos2::new(rect.right(), rect.center().y)));
    top.text(pos, align, text, font, Color32::from_rgb(248, 248, 252));
}

// ------------------------------------------------------------------------------------------------
// Widgets

/// Black skirted knob with the 0..10 scale printed on the skirt (it turns with the knob; the
/// value sits under the fixed mark above it) and a polished metal cap.
pub struct SkirtKnob<'a, P: Param> {
    param: &'a P,
    setter: &'a ParamSetter<'a>,
    diameter: f32,
}

impl<'a, P: Param> SkirtKnob<'a, P> {
    pub fn new(param: &'a P, setter: &'a ParamSetter<'a>) -> Self {
        Self { param, setter, diameter: 50.0 }
    }
    pub fn diameter(mut self, d: f32) -> Self {
        self.diameter = d;
        self
    }
    pub fn size(&self) -> Vec2 {
        Vec2::splat(self.diameter + 14.0)
    }
}

const SKIRT_SWEEP: f32 = 300.0 / 360.0 * TAU;

impl<P: Param> Widget for SkirtKnob<'_, P> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(self.size(), Sense::click_and_drag());
        crate::widgets::handle_param_input(ui, &response, self.param, self.setter, 0.005);
        let painter = ui.painter_at(rect.expand(24.0));
        let c = rect.center();
        let r = self.diameter / 2.0;
        let norm = self.param.unmodulated_normalized_value();
        let hot = response.hovered() || response.dragged();

        // Fixed index mark on the panel.
        let m = c + Vec2::new(0.0, -r - 4.0);
        painter.add(Shape::convex_polygon(
            vec![m + Vec2::new(-2.5, -3.0), m + Vec2::new(2.5, -3.0), m + Vec2::new(0.0, 1.5)],
            SILK,
            Stroke::NONE,
        ));

        // Shadow and skirt.
        painter.circle_filled(c + Vec2::new(2.0, 3.5), r * 1.02, alpha(Color32::BLACK, 0.55));
        radial_circle(
            &painter,
            c,
            r,
            Color32::from_rgb(46, 46, 50),
            Color32::from_rgb(6, 6, 7),
            Vec2::new(-0.3, -0.45),
        );
        painter.circle_stroke(c, r, Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.10)));
        painter.circle_stroke(c, r * 0.97, Stroke::new(1.0_f32, alpha(Color32::BLACK, 0.6)));

        // Printed scale: number k sits at angle (norm - k/10) * sweep from the top.
        let font = theme::label((r * 0.31).max(8.5));
        for k in 0..=10 {
            let a = (norm - k as f32 / 10.0) * SKIRT_SWEEP;
            let d = Vec2::new(a.sin(), -a.cos());
            let p = c + d * r * 0.78;
            let g = painter.layout_no_wrap(k.to_string(), font.clone(), SILK);
            let half = g.size() / 2.0;
            // Rotate the glyph about its centre so it reads radially.
            let rot = Vec2::new(a.cos(), a.sin());
            let off = Vec2::new(half.x * rot.x - half.y * rot.y, half.x * rot.y + half.y * rot.x);
            let col = if k == 0 { alpha(SILK, 0.95) } else { alpha(SILK, 0.85) };
            painter.add(TextShape::new(p - off, g, col).with_angle(a).with_override_text_color(col));
        }

        // Polished cap with machining rings and a sharp highlight.
        let cr = r * 0.52;
        painter.circle_filled(c + Vec2::new(0.8, 1.6), cr, alpha(Color32::BLACK, 0.6));
        radial_circle(
            &painter,
            c,
            cr,
            Color32::from_rgb(246, 246, 250),
            Color32::from_rgb(112, 114, 120),
            Vec2::new(-0.3, -0.4),
        );
        for i in 1..6 {
            painter.circle_stroke(c, cr * i as f32 / 6.0, Stroke::new(0.7_f32, alpha(Color32::BLACK, 0.06)));
        }
        painter.circle_stroke(c, cr, Stroke::new(1.0_f32, alpha(Color32::BLACK, 0.5)));
        painter.circle_filled(c + Vec2::new(-cr * 0.35, -cr * 0.4), cr * 0.22, alpha(Color32::WHITE, 0.55));

        // Value readout while touching.
        if hot {
            let text = self.param.normalized_value_to_string(norm, true);
            let pos = c + Vec2::new(0.0, -r - 16.0);
            let g = painter.layout_no_wrap(text, theme::label(12.0), Color32::WHITE);
            let bg = Rect::from_center_size(pos, g.size() + Vec2::new(10.0, 4.0));
            painter.rect_filled(bg, 4.0, alpha(Color32::BLACK, 0.85));
            painter.rect_stroke(bg, 4.0, Stroke::new(1.0_f32, alpha(LED_RED, 0.6)), egui::StrokeKind::Inside);
            painter.galley(bg.center() - g.size() / 2.0, g, Color32::WHITE);
        }
        response.on_hover_text_at_pointer(self.param.name())
    }
}

/// Chrome bat-handle mini toggle. Two positions for a bool (up = on), or three for a stepped
/// parameter (up = first option). Click the upper or lower half to throw it.
pub struct MiniToggle<'a, P: Param> {
    param: &'a P,
    setter: &'a ParamSetter<'a>,
    positions: usize,
    scale: f32,
    /// true: the first option is "up" (enums); false: on/true is up (bools).
    first_up: bool,
}

impl<'a, P: Param> MiniToggle<'a, P> {
    /// Two-position toggle for a bool parameter: up = on.
    pub fn new(param: &'a P, setter: &'a ParamSetter<'a>) -> Self {
        Self { param, setter, positions: 2, scale: 1.0, first_up: false }
    }
    /// Toggle for a stepped parameter with `positions` options, the first one up.
    pub fn stepped(param: &'a P, setter: &'a ParamSetter<'a>, positions: usize) -> Self {
        Self { param, setter, positions: positions.clamp(2, 3), scale: 1.0, first_up: true }
    }
    pub fn scale(mut self, s: f32) -> Self {
        self.scale = s;
        self
    }
    pub fn size(&self) -> Vec2 {
        Vec2::new(26.0, 46.0) * self.scale
    }
}

impl<P: Param> Widget for MiniToggle<'_, P> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(self.size(), Sense::click());
        let steps = (self.positions - 1) as f32;
        let idx = (self.param.unmodulated_normalized_value() * steps).round() as i32;
        // Position on the switch: 0 = up .. positions-1 = down.
        let pos = if self.first_up { idx } else { self.positions as i32 - 1 - idx };
        if response.clicked() {
            let up = response.interact_pointer_pos().map_or(pos > 0, |p| p.y < rect.center().y);
            let new_pos = if self.positions == 2 {
                if up {
                    0
                } else {
                    1
                }
            } else if up {
                (pos - 1).max(0)
            } else {
                (pos + 1).min(2)
            };
            if new_pos != pos {
                let new_idx = if self.first_up { new_pos } else { self.positions as i32 - 1 - new_pos };
                self.setter.begin_set_parameter(self.param);
                self.setter.set_parameter_normalized(self.param, new_idx as f32 / steps);
                self.setter.end_set_parameter(self.param);
            }
        }
        let s = self.scale;
        let painter = ui.painter_at(rect.expand(6.0));
        let c = rect.center();
        // Hex nut and washer.
        painter.circle_filled(c + Vec2::new(1.0, 2.0) * s, 8.5 * s, alpha(Color32::BLACK, 0.55));
        let hex: Vec<Pos2> = (0..6).map(|i| c + Vec2::angled(i as f32 / 6.0 * TAU) * 8.5 * s).collect();
        painter.add(Shape::convex_polygon(
            hex,
            Color32::from_rgb(150, 152, 158),
            Stroke::new(1.0_f32, alpha(Color32::BLACK, 0.5)),
        ));
        radial_circle(
            &painter,
            c,
            6.2 * s,
            Color32::from_rgb(236, 238, 242),
            Color32::from_rgb(104, 106, 112),
            Vec2::new(-0.3, -0.4),
        );
        painter.circle_filled(c, 3.4 * s, Color32::from_rgb(40, 40, 44));
        // Bat lever.
        let dir = match (self.positions, pos) {
            (_, 0) => -1.0,
            (3, 1) => 0.0,
            _ => 1.0,
        };
        let len = if dir == 0.0 { 3.0 } else { 17.0 } * s;
        let tip = c + Vec2::new(0.0, dir * len);
        if dir != 0.0 {
            painter.line_segment(
                [c + Vec2::new(2.0, 3.0) * s, tip + Vec2::new(2.5, 4.0) * s],
                Stroke::new(5.0 * s, alpha(Color32::BLACK, 0.45)),
            );
            painter.line_segment([c, tip], Stroke::new(4.6 * s, Color32::from_rgb(150, 152, 158)));
            painter.line_segment(
                [c + Vec2::new(-0.8, 0.0) * s, tip + Vec2::new(-0.8, 0.0) * s],
                Stroke::new(1.4 * s, alpha(Color32::WHITE, 0.7)),
            );
        }
        radial_circle(
            &painter,
            tip,
            3.6 * s,
            Color32::from_rgb(250, 250, 252),
            Color32::from_rgb(110, 112, 118),
            Vec2::new(-0.35, -0.4),
        );
        if response.hovered() {
            painter.circle_stroke(c, 11.0 * s, Stroke::new(1.0_f32, alpha(LED_RED, 0.5)));
        }
        response.on_hover_text_at_pointer(format!(
            "{}: {}",
            self.param.name(),
            self.param.normalized_value_to_string(self.param.unmodulated_normalized_value(), true)
        ))
    }
}

/// Graphic-EQ slide fader: black slot, white ribbed cap. Top = maximum.
pub struct EqSlider<'a, P: Param> {
    param: &'a P,
    setter: &'a ParamSetter<'a>,
    length: f32,
}

impl<'a, P: Param> EqSlider<'a, P> {
    pub fn new(param: &'a P, setter: &'a ParamSetter<'a>, length: f32) -> Self {
        Self { param, setter, length }
    }
    pub fn size(&self) -> Vec2 {
        Vec2::new(26.0, self.length + 16.0)
    }
}

impl<P: Param> Widget for EqSlider<'_, P> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(self.size(), Sense::click_and_drag());
        crate::widgets::handle_param_input(ui, &response, self.param, self.setter, 1.0 / self.length);
        let painter = ui.painter_at(rect.expand(16.0));
        let c = rect.center();
        let (top, bottom) = (rect.top() + 8.0, rect.bottom() - 8.0);
        let slot = Rect::from_min_max(Pos2::new(c.x - 2.5, top - 3.0), Pos2::new(c.x + 2.5, bottom + 3.0));
        painter.rect_filled(slot, 2.0, Color32::from_rgb(2, 2, 3));
        painter.rect_stroke(slot, 2.0, Stroke::new(1.0_f32, alpha(Color32::WHITE, 0.08)), egui::StrokeKind::Outside);
        let norm = self.param.unmodulated_normalized_value();
        let y = bottom - (bottom - top) * norm;
        let cap = Rect::from_center_size(Pos2::new(c.x, y), Vec2::new(20.0, 13.0));
        painter.rect_filled(cap.translate(Vec2::new(1.5, 3.0)), 2.5, alpha(Color32::BLACK, 0.6));
        paint::rounded_gradient(&painter, cap, 2.5, Color32::from_rgb(250, 248, 240), Color32::from_rgb(176, 172, 162));
        for k in [-3.5, 0.0, 3.5] {
            let yy = cap.center().y + k;
            painter.line_segment(
                [Pos2::new(cap.left() + 2.0, yy), Pos2::new(cap.right() - 2.0, yy)],
                Stroke::new(1.0_f32, alpha(Color32::BLACK, if k == 0.0 { 0.55 } else { 0.18 })),
            );
        }
        painter.rect_stroke(cap, 2.5, Stroke::new(1.0_f32, alpha(Color32::BLACK, 0.45)), egui::StrokeKind::Inside);
        if response.hovered() || response.dragged() {
            let text = self.param.normalized_value_to_string(norm, true);
            let g = painter.layout_no_wrap(text, theme::label(11.5), Color32::WHITE);
            let bg = Rect::from_center_size(Pos2::new(c.x, cap.top() - 12.0), g.size() + Vec2::new(8.0, 3.0));
            painter.rect_filled(bg, 4.0, alpha(Color32::BLACK, 0.85));
            painter.galley(bg.center() - g.size() / 2.0, g, Color32::WHITE);
        }
        response.on_hover_text_at_pointer(self.param.name())
    }
}

/// Footswitch button: chrome stomp cap with a red LED above, lit when the parameter is on.
pub struct FootButton<'a, P: Param> {
    param: &'a P,
    setter: &'a ParamSetter<'a>,
}

impl<'a, P: Param> FootButton<'a, P> {
    pub fn new(param: &'a P, setter: &'a ParamSetter<'a>) -> Self {
        Self { param, setter }
    }
    pub fn size(&self) -> Vec2 {
        Vec2::new(54.0, 66.0)
    }
}

impl<P: Param> Widget for FootButton<'_, P> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(self.size(), Sense::click());
        let on = self.param.unmodulated_normalized_value() > 0.5;
        if response.clicked() {
            self.setter.begin_set_parameter(self.param);
            self.setter.set_parameter_normalized(self.param, if on { 0.0 } else { 1.0 });
            self.setter.end_set_parameter(self.param);
        }
        let painter = ui.painter_at(rect.expand(16.0));
        red_led(&painter, Pos2::new(rect.center().x, rect.top() + 8.0), if on { 1.0 } else { 0.0 });
        let c = Pos2::new(rect.center().x, rect.bottom() - 22.0);
        let down = response.is_pointer_button_down_on();
        painter.circle_filled(c + Vec2::new(1.5, 3.0), 18.0, alpha(Color32::BLACK, 0.6));
        let hex: Vec<Pos2> = (0..6).map(|i| c + Vec2::angled(i as f32 / 6.0 * TAU) * 19.0).collect();
        painter.add(Shape::convex_polygon(
            hex,
            Color32::from_rgb(120, 122, 128),
            Stroke::new(1.0_f32, alpha(Color32::BLACK, 0.5)),
        ));
        let cap = if down { 12.0 } else { 13.5 };
        radial_circle(
            &painter,
            c,
            cap,
            Color32::from_rgb(244, 244, 248),
            Color32::from_rgb(96, 98, 104),
            Vec2::new(-0.3, -0.4),
        );
        painter.circle_stroke(c, cap, Stroke::new(1.0_f32, alpha(Color32::BLACK, 0.4)));
        if response.hovered() {
            painter.circle_stroke(c, 21.0, Stroke::new(1.0_f32, alpha(LED_RED, 0.5)));
        }
        response.on_hover_text_at_pointer(format!(
            "{}: {}",
            self.param.name(),
            self.param.normalized_value_to_string(self.param.unmodulated_normalized_value(), true)
        ))
    }
}
