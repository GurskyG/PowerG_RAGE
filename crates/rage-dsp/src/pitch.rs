//! Monophonic pitch detection for tuners (YIN), plus note naming.
//!
//! Not real-time safe in the sense of `process()`: it needs a scratch buffer. Run it on the GUI
//! thread over a [`crate::SampleTap`] snapshot, with a [`PitchDetector`] made once up front.

/// Reusable YIN detector. Make it once (it owns its scratch buffer), then call
/// [`PitchDetector::detect`] as often as you like.
pub struct PitchDetector {
    diff: Vec<f32>,
}

/// A detected note.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    pub freq: f32,
    /// MIDI note number of the nearest semitone (E2 = 40).
    pub midi: i32,
    /// Offset from that semitone, -50..50 cents.
    pub cents: f32,
}

const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

impl Note {
    pub fn from_freq(freq: f32) -> Self {
        let m = 69.0 + 12.0 * (freq / 440.0).log2();
        let midi = m.round() as i32;
        Self { freq, midi, cents: (m - midi as f32) * 100.0 }
    }
    /// Note name without octave, e.g. "F#".
    pub fn name(&self) -> &'static str {
        NAMES[self.midi.rem_euclid(12) as usize]
    }
    pub fn octave(&self) -> i32 {
        self.midi.div_euclid(12) - 1
    }
}

impl PitchDetector {
    /// `max_lag` is the longest period, in samples, that can be found (sr / lowest frequency).
    pub fn new(max_lag: usize) -> Self {
        Self { diff: vec![0.0; max_lag + 2] }
    }

    /// Find the fundamental of `x` (sample rate `sr`), or `None` when the signal is too quiet or
    /// not periodic enough. `x` should be at least twice the longest period long.
    pub fn detect(&mut self, x: &[f32], sr: f32, min_freq: f32, max_freq: f32) -> Option<f32> {
        let rms = (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt();
        if rms < 1e-3 {
            return None;
        }
        let max_lag = ((sr / min_freq) as usize).min(self.diff.len() - 2).min(x.len() / 2);
        let min_lag = ((sr / max_freq) as usize).max(2);
        if max_lag <= min_lag + 2 {
            return None;
        }
        let w = x.len() - max_lag;
        // Difference function and cumulative mean normalisation (YIN steps 2 and 3).
        let d = &mut self.diff;
        d[0] = 1.0;
        let mut running = 0.0;
        for tau in 1..=max_lag {
            let mut s = 0.0;
            for i in 0..w {
                let e = x[i] - x[i + tau];
                s += e * e;
            }
            running += s;
            d[tau] = if running > 0.0 { s * tau as f32 / running } else { 1.0 };
        }
        // Absolute threshold: first dip under 0.15, walked down to its local minimum.
        let mut tau = min_lag;
        let mut found = None;
        while tau < max_lag {
            if d[tau] < 0.15 {
                while tau + 1 < max_lag && d[tau + 1] < d[tau] {
                    tau += 1;
                }
                found = Some(tau);
                break;
            }
            tau += 1;
        }
        let tau = found?;
        // Parabolic interpolation for sub-sample accuracy.
        let (a, b, c) = (d[tau - 1], d[tau], d[tau + 1]);
        let den = a - 2.0 * b + c;
        let shift = if den.abs() > 1e-9 { 0.5 * (a - c) / den } else { 0.0 };
        Some(sr / (tau as f32 + shift.clamp(-1.0, 1.0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(f: f32, sr: f32, n: usize) -> Vec<f32> {
        // A guitar-ish tone: fundamental plus strong harmonics.
        (0..n)
            .map(|i| {
                let t = i as f32 / sr;
                let w = 2.0 * std::f32::consts::PI * f * t;
                0.3 * w.sin() + 0.25 * (2.0 * w).sin() + 0.15 * (3.0 * w).sin()
            })
            .collect()
    }

    #[test]
    fn finds_guitar_strings() {
        let sr = 24000.0;
        let mut det = PitchDetector::new(600);
        for f in [41.2, 82.41, 110.0, 146.83, 196.0, 246.94, 329.63] {
            let got = det.detect(&tone(f, sr, 2048), sr, 38.0, 1200.0).expect("no pitch");
            let cents = 1200.0 * (got / f).log2();
            assert!(cents.abs() < 2.0, "{f} Hz read as {got} Hz");
        }
    }

    #[test]
    fn silence_has_no_pitch() {
        let mut det = PitchDetector::new(600);
        assert_eq!(det.detect(&[0.0; 2048], 24000.0, 38.0, 1200.0), None);
    }

    #[test]
    fn names_notes() {
        let n = Note::from_freq(82.41);
        assert_eq!((n.name(), n.octave(), n.midi), ("E", 2, 40));
        assert!(n.cents.abs() < 1.0);
        let sharp = Note::from_freq(440.0 * 2f32.powf(20.0 / 1200.0));
        assert_eq!(sharp.name(), "A");
        assert!((sharp.cents - 20.0).abs() < 0.5);
    }
}
