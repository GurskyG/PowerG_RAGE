//! Colours and fonts.

use nih_plug_egui::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId};
use std::sync::Arc;

pub const BLACK: Color32 = Color32::from_rgb(10, 10, 12);
pub const CHARCOAL: Color32 = Color32::from_rgb(26, 26, 30);
pub const GUNMETAL: Color32 = Color32::from_rgb(52, 54, 60);
pub const STEEL: Color32 = Color32::from_rgb(150, 154, 162);
pub const CHROME: Color32 = Color32::from_rgb(214, 218, 226);
pub const BONE: Color32 = Color32::from_rgb(232, 226, 210);
pub const RAGE_RED: Color32 = Color32::from_rgb(230, 22, 30);
pub const EMBER: Color32 = Color32::from_rgb(255, 96, 20);
pub const HOT_YELLOW: Color32 = Color32::from_rgb(255, 196, 60);
pub const TOXIC: Color32 = Color32::from_rgb(120, 255, 90);

// "Velvet" family (clean amp, delay, reverb): smoky blue with cream.
pub const SMOKE_BLUE: Color32 = Color32::from_rgb(70, 98, 128);
pub const MIDNIGHT: Color32 = Color32::from_rgb(16, 24, 38);
pub const CREAM: Color32 = Color32::from_rgb(242, 232, 206);
pub const BRASS: Color32 = Color32::from_rgb(214, 176, 104);
pub const SOFT_AMBER: Color32 = Color32::from_rgb(255, 190, 110);

/// Font family used for logos and big titles.
pub fn logo_family() -> FontFamily {
    FontFamily::Name("rage-logo".into())
}

/// Font family for script logos (the jazzy "Velvet" family).
pub fn script_family() -> FontFamily {
    FontFamily::Name("rage-script".into())
}

pub fn script(size: f32) -> FontId {
    FontId::new(size, script_family())
}

pub fn logo(size: f32) -> FontId {
    FontId::new(size, logo_family())
}

pub fn label(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Install the RAGE fonts. Call once from the editor's `build` closure.
pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "metal-mania".into(),
        Arc::new(FontData::from_static(include_bytes!("../assets/fonts/MetalMania-Regular.ttf"))),
    );
    fonts
        .font_data
        .insert("oswald".into(), Arc::new(FontData::from_static(include_bytes!("../assets/fonts/Oswald.ttf"))));
    fonts.font_data.insert(
        "pacifico".into(),
        Arc::new(FontData::from_static(include_bytes!("../assets/fonts/Pacifico-Regular.ttf"))),
    );
    fonts.families.insert(logo_family(), vec!["metal-mania".into(), "oswald".into()]);
    fonts.families.insert(script_family(), vec!["pacifico".into(), "oswald".into()]);
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "oswald".into());
    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = BLACK;
    style.interaction.tooltip_delay = 0.25;
    ctx.set_style(style);
}

/// Linear blend between two colours, `t` in 0..1.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// The same colour at a given opacity (0..1).
pub fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}
