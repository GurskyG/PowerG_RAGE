//! Built-in tuner display: reads a [`SampleTap`] of the clean input on the GUI thread, finds the
//! pitch with [`rage_dsp::PitchDetector`] and draws a note name with a segmented cents strip.
//!
//! ```ignore
//! // Audio thread: tap.push(x) for every input sample.
//! // Editor state: let mut tuner = Tuner::new();
//! // Each frame:   tuner.update(&tap, sample_rate); tuner.draw(&painter, rect, &pal);
//! ```

use crate::modern::Palette;
use crate::theme::{self, alpha, mix};
use nih_plug_egui::egui::{self, Align2, Color32, Painter, Pos2, Rect, Stroke, Vec2};
use rage_dsp::{Note, PitchDetector, SampleTap};

/// Samples a tap should hold for the tuner (about 85 ms at 48 kHz).
pub const TAP_LEN: usize = 4096;
const LOWEST: f32 = 38.0; // a little under drop-A (55 Hz) and the 7-string low B (30.9 Hz is out)
const HIGHEST: f32 = 1300.0;

pub struct Tuner {
    det: PitchDetector,
    raw: Vec<f32>,
    dec: Vec<f32>,
    note: Option<Note>,
    cents: f32,
    /// Frames since the last good reading, to hold the display briefly after the note dies.
    stale: u32,
}

impl Default for Tuner {
    fn default() -> Self {
        Self::new()
    }
}

impl Tuner {
    pub fn new() -> Self {
        Self {
            det: PitchDetector::new(1400),
            raw: vec![0.0; TAP_LEN],
            dec: vec![0.0; TAP_LEN / 2],
            note: None,
            cents: 0.0,
            stale: u32::MAX,
        }
    }

    /// The note on screen, if any.
    pub fn note(&self) -> Option<Note> {
        self.note
    }

    /// Analyse the newest samples. `sr` is the tap's sample rate.
    pub fn update(&mut self, tap: &SampleTap, sr: f32) {
        tap.snapshot(&mut self.raw);
        // Halve the rate (pair average is enough of a low-pass for pitch) to quarter the work.
        let (buf, rate) = if sr > 60000.0 {
            // 88.2/96 kHz: decimate by 4 into the same buffer length (newest half of the tap).
            let n = self.dec.len() / 2;
            let start = self.raw.len() - n * 4;
            for i in 0..n {
                let j = start + i * 4;
                self.dec[i] = 0.25 * (self.raw[j] + self.raw[j + 1] + self.raw[j + 2] + self.raw[j + 3]);
            }
            (&self.dec[..n], sr / 4.0)
        } else {
            for (i, d) in self.dec.iter_mut().enumerate() {
                *d = 0.5 * (self.raw[2 * i] + self.raw[2 * i + 1]);
            }
            (&self.dec[..], sr / 2.0)
        };
        match self.det.detect(buf, rate, LOWEST, HIGHEST) {
            Some(f) => {
                let n = Note::from_freq(f);
                if self.note.map(|o| o.midi) == Some(n.midi) && self.stale < 10 {
                    self.cents += (n.cents - self.cents) * 0.35; // settle the needle
                } else {
                    self.cents = n.cents;
                }
                self.note = Some(n);
                self.stale = 0;
            }
            None => {
                self.stale = self.stale.saturating_add(1);
                if self.stale > 40 {
                    self.note = None;
                }
            }
        }
    }

    /// Draw into `rect` (about 300 x 120 works well).
    pub fn draw(&self, painter: &Painter, rect: Rect, pal: &Palette) {
        painter.rect_filled(rect, 10.0, alpha(Color32::BLACK, 0.45));
        painter.rect_stroke(rect, 10.0, Stroke::new(1.0_f32, alpha(pal.muted, 0.15)), egui::StrokeKind::Inside);

        let live = self.stale < 6;
        let in_tune = self.note.is_some() && self.cents.abs() < 3.0;
        let green = Color32::from_rgb(90, 255, 140);
        let lit = if in_tune { green } else { pal.accent };

        // Note name.
        let (name, octave) = match self.note {
            Some(n) => (n.name().to_string(), n.octave().to_string()),
            None => ("—".to_string(), String::new()),
        };
        let center = Pos2::new(rect.center().x, rect.top() + rect.height() * 0.42);
        let col = if self.note.is_none() {
            alpha(pal.muted, 0.5)
        } else if live {
            mix(pal.text, lit, 0.35)
        } else {
            alpha(pal.text, 0.5)
        };
        let g = painter.layout_no_wrap(name, theme::label(40.0), col);
        let w = g.size().x;
        painter.galley(center - g.size() / 2.0, g, col);
        if !octave.is_empty() {
            painter.text(
                center + Vec2::new(w / 2.0 + 3.0, 8.0),
                Align2::LEFT_CENTER,
                octave,
                theme::label(14.0),
                alpha(col, 0.8),
            );
        }
        if let Some(n) = self.note {
            painter.text(
                rect.right_top() + Vec2::new(-14.0, 12.0),
                Align2::RIGHT_TOP,
                format!("{:.1} Hz", n.freq),
                theme::label(11.0),
                pal.muted,
            );
            painter.text(
                rect.left_center() + Vec2::new(14.0, -2.0),
                Align2::LEFT_CENTER,
                "b",
                theme::label(18.0),
                alpha(pal.muted, if self.cents < -3.0 { 1.0 } else { 0.4 }),
            );
            painter.text(
                rect.right_center() + Vec2::new(-14.0, -2.0),
                Align2::RIGHT_CENTER,
                "#",
                theme::label(18.0),
                alpha(pal.muted, if self.cents > 3.0 { 1.0 } else { 0.4 }),
            );
        }

        // Cents strip: 21 segments, -50..+50, the centre one wider.
        let strip_y = rect.bottom() - 22.0;
        let n: i32 = 21;
        let span = rect.width() - 40.0;
        let step = span / n as f32;
        let active = self.note.map(|_| ((self.cents / 5.0).round() as i32 + 10).clamp(0, 20));
        for i in 0..n {
            let x = rect.left() + 20.0 + step * (i as f32 + 0.5);
            let centre = i == 10;
            let h = if centre { 16.0 } else { 10.0 - (i as f32 - 10.0).abs() * 0.25 };
            let seg = Rect::from_center_size(Pos2::new(x, strip_y), Vec2::new(step * 0.55, h));
            let on = active == Some(i);
            let base = if centre { alpha(green, 0.25) } else { alpha(pal.muted, 0.18) };
            let c = if on {
                if live {
                    lit
                } else {
                    alpha(lit, 0.5)
                }
            } else {
                base
            };
            if on && live {
                crate::paint::radial_glow(painter, seg.center(), Vec2::splat(12.0), lit, 0.5);
            }
            painter.rect_filled(seg, 2.0, c);
        }
    }
}
