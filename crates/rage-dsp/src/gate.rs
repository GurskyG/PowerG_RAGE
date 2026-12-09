//! Noise gate with hysteresis and hold. Essential for tight, silent high-gain stops.

use crate::db_to_gain;

pub struct NoiseGate {
    sr: f32,
    env: f32,
    env_att: f32,
    env_rel: f32,
    gain: f32,
    open_coef: f32,
    close_coef: f32,
    hold_samples: u32,
    hold_left: u32,
    open: bool,
    threshold: f32,
}

impl NoiseGate {
    pub fn new(sr: f32) -> Self {
        let mut g = Self {
            sr,
            env: 0.0,
            env_att: 0.0,
            env_rel: 0.0,
            gain: 0.0,
            open_coef: 0.0,
            close_coef: 0.0,
            hold_samples: 0,
            hold_left: 0,
            open: false,
            threshold: db_to_gain(-60.0),
        };
        g.set_sample_rate(sr);
        g
    }

    fn coef(ms: f32, sr: f32) -> f32 {
        (-1.0 / (ms * 0.001 * sr)).exp()
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        self.sr = sr;
        self.env_att = Self::coef(0.5, sr);
        self.env_rel = Self::coef(40.0, sr);
        self.open_coef = Self::coef(0.8, sr);
        self.hold_samples = (0.025 * sr) as u32;
        self.set_release_ms(90.0);
    }

    /// Threshold in dBFS. At or below -96 dB the gate is effectively off.
    pub fn set_threshold_db(&mut self, db: f32) {
        self.threshold = if db <= -96.0 { 0.0 } else { db_to_gain(db) };
    }

    pub fn set_release_ms(&mut self, ms: f32) {
        self.close_coef = Self::coef(ms.max(1.0), self.sr);
    }

    pub fn reset(&mut self) {
        self.env = 0.0;
        self.gain = 0.0;
        self.open = false;
        self.hold_left = 0;
    }

    /// Current gate gain, 0 (closed) .. 1 (open). Useful for an LED in the UI.
    pub fn gain(&self) -> f32 {
        self.gain
    }

    /// Detect on `key` (normally the clean guitar input) and apply the gate to `x`.
    #[inline]
    pub fn process(&mut self, key: f32, x: f32) -> f32 {
        if self.threshold <= 0.0 {
            self.gain = 1.0;
            return x;
        }
        let a = key.abs();
        let c = if a > self.env { self.env_att } else { self.env_rel };
        self.env = a + c * (self.env - a);

        // Hysteresis: open at threshold, close 6 dB below it.
        if self.env > self.threshold {
            self.open = true;
            self.hold_left = self.hold_samples;
        } else if self.env < self.threshold * 0.5 {
            if self.hold_left > 0 {
                self.hold_left -= 1;
            } else {
                self.open = false;
            }
        }

        let target = if self.open { 1.0 } else { 0.0 };
        let c = if self.open { self.open_coef } else { self.close_coef };
        self.gain = target + c * (self.gain - target);
        x * self.gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gate_closes_on_silence_and_opens_on_signal() {
        let mut g = NoiseGate::new(48000.0);
        g.set_threshold_db(-50.0);
        for i in 0..4800 {
            let s = (i as f32 * 0.1).sin() * 0.5;
            g.process(s, s);
        }
        assert!(g.gain() > 0.99);
        for _ in 0..48000 {
            g.process(0.0001, 0.0001);
        }
        assert!(g.gain() < 0.01);
    }
}
