//! Image-based ("photo-realistic") UIs: pre-rendered backgrounds and filmstrip sprites.
//!
//! A plugin embeds PNGs with `include_bytes!` and draws them through a [`Sheet`]: a grid of
//! equal frames (one frame for a background, N for a knob's rotation, a few for switch
//! positions). Assets are drawn at a fixed logical size, so render them at 2x for sharp results on
//! high-DPI screens; mipmaps keep them smooth at 1x.
//!
//! Textures are decoded once per editor window and cached in the egui context.

use crate::theme::{self, alpha};
use nih_plug::prelude::{Param, ParamSetter};
use nih_plug_egui::egui::{
    self, Color32, ColorImage, Context, Id, Painter, Pos2, Rect, Response, Sense, TextureFilter, TextureHandle,
    TextureOptions, TextureWrapMode, Ui, Vec2, Widget,
};
use std::sync::Arc;

/// A texture split into `cols` x `rows` equal frames.
#[derive(Clone)]
pub struct Sheet {
    tex: TextureHandle,
    cols: usize,
    count: usize,
    frame_px: [usize; 2],
}

impl Sheet {
    /// Decode `png` (RGBA or RGB, 8 bit) once and keep it for the life of the egui context.
    /// `frame_px` is one frame's size in pixels; frames are read left to right, top to bottom.
    pub fn load(ctx: &Context, name: &'static str, png: &'static [u8], frame_px: [usize; 2], count: usize) -> Sheet {
        let id = Id::new(("rage-sprite", name));
        if let Some(s) = ctx.data(|d| d.get_temp::<Arc<Sheet>>(id)) {
            return (*s).clone();
        }
        let image = decode(png).unwrap_or_else(|e| {
            nih_plug::nih_log!("sprite {name}: {e}");
            ColorImage::new(frame_px, Color32::TRANSPARENT)
        });
        let cols = (image.size[0] / frame_px[0]).max(1);
        let opts = TextureOptions {
            magnification: TextureFilter::Linear,
            minification: TextureFilter::Linear,
            wrap_mode: TextureWrapMode::ClampToEdge,
            mipmap_mode: Some(TextureFilter::Linear),
        };
        let tex = ctx.load_texture(name, image, opts);
        let sheet = Sheet { tex, cols, count: count.max(1), frame_px };
        ctx.data_mut(|d| d.insert_temp(id, Arc::new(sheet.clone())));
        sheet
    }

    pub fn count(&self) -> usize {
        self.count
    }

    /// Draw frame `i` into `rect` (logical points).
    pub fn draw(&self, painter: &Painter, rect: Rect, i: usize) {
        self.draw_tinted(painter, rect, i, Color32::WHITE);
    }

    pub fn draw_tinted(&self, painter: &Painter, rect: Rect, i: usize, tint: Color32) {
        let i = i.min(self.count - 1);
        let [tw, th] = self.tex.size();
        let (c, r) = (i % self.cols, i / self.cols);
        let (fw, fh) = (self.frame_px[0] as f32 / tw as f32, self.frame_px[1] as f32 / th as f32);
        let uv = Rect::from_min_size(Pos2::new(c as f32 * fw, r as f32 * fh), Vec2::new(fw, fh));
        painter.image(self.tex.id(), rect, uv, tint);
    }

    /// Draw the frame for a normalized value in 0..=1 (filmstrips).
    pub fn draw_norm(&self, painter: &Painter, rect: Rect, norm: f32) {
        let i = (norm.clamp(0.0, 1.0) * (self.count - 1) as f32).round() as usize;
        self.draw(painter, rect, i);
    }
}

/// Decode an 8-bit PNG into an egui image.
pub fn decode(bytes: &[u8]) -> Result<ColorImage, String> {
    let mut decoder = png::Decoder::new(bytes);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let size = [info.width as usize, info.height as usize];
    let data = &buf[..info.buffer_size()];
    Ok(match info.color_type {
        png::ColorType::Rgba => ColorImage::from_rgba_unmultiplied(size, data),
        png::ColorType::Rgb => ColorImage::from_rgb(size, data),
        png::ColorType::GrayscaleAlpha => {
            let rgba: Vec<u8> = data.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect();
            ColorImage::from_rgba_unmultiplied(size, &rgba)
        }
        png::ColorType::Grayscale => {
            let rgb: Vec<u8> = data.iter().flat_map(|&g| [g, g, g]).collect();
            ColorImage::from_rgb(size, &rgb)
        }
        png::ColorType::Indexed => return Err("indexed PNG was not expanded".into()),
    })
}

/// Small black value tag above a control while it is touched.
pub fn readout(painter: &Painter, at: Pos2, text: String, accent: Color32) {
    let g = painter.layout_no_wrap(text, theme::label(12.0), Color32::WHITE);
    let bg = Rect::from_center_size(at, g.size() + Vec2::new(10.0, 4.0));
    painter.rect_filled(bg, 4.0, alpha(Color32::BLACK, 0.85));
    painter.rect_stroke(bg, 4.0, egui::Stroke::new(1.0_f32, alpha(accent, 0.6)), egui::StrokeKind::Inside);
    painter.galley(bg.center() - g.size() / 2.0, g, Color32::WHITE);
}

fn value_text<P: Param>(p: &P) -> String {
    p.normalized_value_to_string(p.unmodulated_normalized_value(), true)
}

/// Rotary control drawn from a filmstrip (frame 0 = minimum). Drag, scroll, double-click to reset.
pub struct SpriteKnob<'a, P: Param> {
    param: &'a P,
    setter: &'a ParamSetter<'a>,
    sheet: &'a Sheet,
    /// Size the frame is drawn at, in points.
    frame: Vec2,
    /// Size of the grab area, in points (the knob itself, not its shadow).
    hit: Vec2,
    accent: Color32,
}

impl<'a, P: Param> SpriteKnob<'a, P> {
    pub fn new(param: &'a P, setter: &'a ParamSetter<'a>, sheet: &'a Sheet, frame: Vec2, hit: Vec2) -> Self {
        Self { param, setter, sheet, frame, hit, accent: Color32::from_rgb(255, 56, 44) }
    }
    pub fn accent(mut self, c: Color32) -> Self {
        self.accent = c;
        self
    }
    pub fn size(&self) -> Vec2 {
        self.hit
    }
}

impl<P: Param> Widget for SpriteKnob<'_, P> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(self.hit, Sense::click_and_drag());
        crate::widgets::handle_param_input(ui, &response, self.param, self.setter, 0.005);
        let painter = ui.painter_at(Rect::from_center_size(rect.center(), self.frame).expand(40.0));
        let norm = self.param.unmodulated_normalized_value();
        self.sheet.draw_norm(&painter, Rect::from_center_size(rect.center(), self.frame), norm);
        if response.hovered() || response.dragged() {
            readout(&painter, rect.center() - Vec2::new(0.0, self.hit.y / 2.0 + 16.0), value_text(self.param), self.accent);
        }
        response.on_hover_text_at_pointer(self.param.name())
    }
}

/// Lever switch drawn from a sheet of positions (frame 0 = up, last = down). Two positions for a
/// bool (up = on) or a 2-option enum, three for a 3-option enum (`stepped`, first option up).
/// Click above the pivot to throw it up, below to throw it down.
pub struct SpriteToggle<'a, P: Param> {
    param: &'a P,
    setter: &'a ParamSetter<'a>,
    sheet: &'a Sheet,
    frame: Vec2,
    positions: usize,
    first_up: bool,
    accent: Color32,
}

impl<'a, P: Param> SpriteToggle<'a, P> {
    /// Two-position bool switch (up = on). The sheet holds up, centre, down.
    pub fn new(param: &'a P, setter: &'a ParamSetter<'a>, sheet: &'a Sheet, frame: Vec2) -> Self {
        Self { param, setter, sheet, frame, positions: 2, first_up: false, accent: Color32::from_rgb(255, 56, 44) }
    }
    /// Stepped parameter with 2 or 3 options, the first one up.
    pub fn stepped(param: &'a P, setter: &'a ParamSetter<'a>, sheet: &'a Sheet, frame: Vec2, positions: usize) -> Self {
        Self { positions: positions.clamp(2, 3), first_up: true, ..Self::new(param, setter, sheet, frame) }
    }
    pub fn size(&self) -> Vec2 {
        Vec2::new(self.frame.x.min(28.0), self.frame.y * 0.85)
    }
}

impl<P: Param> Widget for SpriteToggle<'_, P> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(self.size(), Sense::click());
        let steps = (self.positions - 1) as f32;
        let idx = (self.param.unmodulated_normalized_value() * steps).round() as i32;
        let pos = if self.first_up { idx } else { self.positions as i32 - 1 - idx };
        if response.clicked() {
            let up = response.interact_pointer_pos().map_or(pos > 0, |p| p.y < rect.center().y);
            let last = self.positions as i32 - 1;
            let new_pos = if self.positions == 2 {
                if up {
                    0
                } else {
                    1
                }
            } else if up {
                (pos - 1).max(0)
            } else {
                (pos + 1).min(last)
            };
            if new_pos != pos {
                let new_idx = if self.first_up { new_pos } else { last - new_pos };
                self.setter.begin_set_parameter(self.param);
                self.setter.set_parameter_normalized(self.param, new_idx as f32 / steps);
                self.setter.end_set_parameter(self.param);
            }
        }
        // Sheet frames: 0 up, 1 centre, 2 down.
        let frame = match (self.positions, pos) {
            (_, 0) => 0,
            (3, 1) => 1,
            _ => 2,
        };
        let painter = ui.painter_at(Rect::from_center_size(rect.center(), self.frame).expand(30.0));
        self.sheet.draw(&painter, Rect::from_center_size(rect.center(), self.frame), frame);
        if response.hovered() {
            readout(&painter, rect.center() - Vec2::new(0.0, self.frame.y / 2.0 + 10.0), value_text(self.param), self.accent);
        }
        response.on_hover_text_at_pointer(self.param.name())
    }
}

/// Vertical slide fader: the slot is part of the background; this draws the cap sprite.
pub struct SpriteSlider<'a, P: Param> {
    param: &'a P,
    setter: &'a ParamSetter<'a>,
    sheet: &'a Sheet,
    cap: Vec2,
    length: f32,
    accent: Color32,
}

impl<'a, P: Param> SpriteSlider<'a, P> {
    /// `length`: travel of the cap centre in points; `cap`: size the cap frame is drawn at.
    pub fn new(param: &'a P, setter: &'a ParamSetter<'a>, sheet: &'a Sheet, cap: Vec2, length: f32) -> Self {
        Self { param, setter, sheet, cap, length, accent: Color32::from_rgb(255, 56, 44) }
    }
    pub fn size(&self) -> Vec2 {
        Vec2::new(self.cap.x * 0.8, self.length + self.cap.y * 0.6)
    }
}

impl<P: Param> Widget for SpriteSlider<'_, P> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(self.size(), Sense::click_and_drag());
        crate::widgets::handle_param_input(ui, &response, self.param, self.setter, 1.0 / self.length);
        let painter = ui.painter_at(rect.expand(30.0));
        let norm = self.param.unmodulated_normalized_value();
        let c = rect.center();
        let y = c.y + self.length / 2.0 - self.length * norm;
        let cap = Rect::from_center_size(Pos2::new(c.x, y), self.cap);
        self.sheet.draw(&painter, cap, 0);
        if response.hovered() || response.dragged() {
            readout(&painter, Pos2::new(c.x, cap.top() - 8.0), value_text(self.param), self.accent);
        }
        response.on_hover_text_at_pointer(self.param.name())
    }
}

/// Latching push switch (footswitch): sheet frame 0 = up, 1 = held down. Toggles a bool param.
pub struct SpriteButton<'a, P: Param> {
    param: &'a P,
    setter: &'a ParamSetter<'a>,
    sheet: &'a Sheet,
    frame: Vec2,
}

impl<'a, P: Param> SpriteButton<'a, P> {
    pub fn new(param: &'a P, setter: &'a ParamSetter<'a>, sheet: &'a Sheet, frame: Vec2) -> Self {
        Self { param, setter, sheet, frame }
    }
    pub fn size(&self) -> Vec2 {
        self.frame * 0.75
    }
}

impl<P: Param> Widget for SpriteButton<'_, P> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(self.size(), Sense::click());
        let on = self.param.unmodulated_normalized_value() > 0.5;
        if response.clicked() {
            self.setter.begin_set_parameter(self.param);
            self.setter.set_parameter_normalized(self.param, if on { 0.0 } else { 1.0 });
            self.setter.end_set_parameter(self.param);
        }
        let painter = ui.painter_at(Rect::from_center_size(rect.center(), self.frame).expand(20.0));
        let down = response.is_pointer_button_down_on();
        self.sheet.draw(&painter, Rect::from_center_size(rect.center(), self.frame), usize::from(down));
        response.on_hover_text_at_pointer(format!("{}: {}", self.param.name(), value_text(self.param)))
    }
}

/// An LED from a two-frame sheet (off, on), cross-faded by `level`, with a soft glow when lit.
pub fn led(painter: &Painter, sheet: &Sheet, center: Pos2, size: f32, level: f32, glow: Color32) {
    let rect = Rect::from_center_size(center, Vec2::splat(size));
    sheet.draw(painter, rect, 0);
    if level > 0.0 {
        let a = level.clamp(0.0, 1.0);
        sheet.draw_tinted(painter, rect, 1, Color32::from_white_alpha((a * 255.0) as u8));
        crate::paint::radial_glow(painter, center, Vec2::splat(size * 1.1), glow, 0.2 * a);
    }
}
