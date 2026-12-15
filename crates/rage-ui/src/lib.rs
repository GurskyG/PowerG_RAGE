//! The PowerG RAGE look: shared egui widgets and painters for every pedal and amp.
//!
//! * [`theme`]: colours and fonts (Metal Mania for logos, Oswald for labels).
//! * [`widgets`]: parameter-aware [`widgets::Knob`], [`widgets::Footswitch`],
//!   [`widgets::ToggleSwitch`] and [`widgets::Led`].
//! * [`paint`]: background painters for pedal enclosures and amp heads.
//!
//! Plugins position widgets absolutely with `ui.put(rect, widget)` on a fixed-size canvas, which
//! keeps layouts pixel-exact and easy to describe when vibe coding a new design.

pub mod cab_rack;
pub mod combo;
pub mod luxe;
pub mod modern;
pub mod paint;
pub mod sprite;
pub mod theme;
pub mod tuner;
pub mod widgets;

pub use nih_plug_egui::egui;

use nih_plug_egui::egui::{Pos2, Rect, Response, Ui, Vec2, Widget};

/// Place a widget so its allocated area is centred on `center`.
pub fn place(ui: &mut Ui, center: Pos2, size: Vec2, widget: impl Widget) -> Response {
    ui.put(Rect::from_center_size(center, size), widget)
}

/// Full-window canvas with no margins or background: draw everything yourself inside `add`.
pub fn canvas(ctx: &egui::Context, add: impl FnOnce(&mut Ui)) {
    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(theme::BLACK)).show(ctx, |ui| add(ui));
}
