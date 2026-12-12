//! Multi-stage phaser: a chain of first-order all-pass filters swept by an LFO, with feedback.
//!
//! ```ignore
//! let mut ph = Phaser::new(6);
//! let y = ph.process(x, sweep01, feedback, sr); // sweep01 in 0..1 from your LFO
//! ```

use std::f32::consts::PI;

/// Up to 12 first-order all-pass stages.
pub const MAX_STAGES: usize = 12;

#[derive(Clone, Copy, Debug)]
pub struct Phaser {
    stages: usize,
    z: [f32; MAX_STAGES],
    fb_state: f32,
    /// Lowest and highest notch sweep, Hz.
    pub min_hz: f32,
    pub max_hz: f32,
}

impl Phaser {
    pub fn new(stages: usize) -> Self {
        Self { stages: stages.clamp(2, MAX_STAGES), z: [0.0; MAX_STAGES], fb_state: 0.0, min_hz: 180.0, max_hz: 3800.0 }
    }

    pub fn set_stages(&mut self, stages: usize) {
        self.stages = stages.clamp(2, MAX_STAGES);
    }

    pub fn reset(&mut self) {
        self.z = [0.0; MAX_STAGES];
        self.fb_state = 0.0;
    }

    /// Process one sample and return only the all-passed ("wet") signal. Mix it 50/50 with the
    /// input for the classic notches. `sweep` is 0..1 (exponential between `min_hz` and
    /// `max_hz`), `feedback` is -0.9..0.9.
    #[inline]
    pub fn process_wet(&mut self, x: f32, sweep: f32, feedback: f32, sr: f32) -> f32 {
        let f = self.min_hz * (self.max_hz / self.min_hz).powf(sweep.clamp(0.0, 1.0));
        // Bilinear first-order all-pass coefficient.
        let t = (PI * f / sr).tan();
        let a = (t - 1.0) / (t + 1.0);
        let mut s = x + self.fb_state * feedback.clamp(-0.9, 0.9);
        for z in self.z.iter_mut().take(self.stages) {
            let y = a * s + *z;
            *z = s - a * y;
            s = y;
        }
        // Gentle saturation keeps high feedback settings musical and bounded.
        self.fb_state = s.clamp(-2.0, 2.0);
        s
    }

    /// Classic phaser output: input plus all-passed signal, scaled to unity at the peaks.
    #[inline]
    pub fn process(&mut self, x: f32, sweep: f32, feedback: f32, sr: f32) -> f32 {
        0.5 * (x + self.process_wet(x, sweep, feedback, sr))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allpass_chain_keeps_energy_and_mix_makes_a_notch() {
        let sr = 48000.0;
        // Find the response to a sine near the first notch: should be much quieter than others.
        let level = |freq: f32| {
            let mut ph = Phaser::new(4);
            let mut peak = 0.0f32;
            for n in 0..48000 {
                let x = (2.0 * PI * freq * n as f32 / sr).sin();
                let y = ph.process(x, 0.5, 0.0, sr);
                if n > 24000 {
                    peak = peak.max(y.abs());
                }
            }
            peak
        };
        let levels: Vec<f32> = [100.0, 300.0, 600.0, 800.0, 1200.0, 3000.0, 8000.0].iter().map(|&f| level(f)).collect();
        let min = levels.iter().cloned().fold(1.0, f32::min);
        let max = levels.iter().cloned().fold(0.0, f32::max);
        assert!(max <= 1.01, "phaser should never boost without feedback: {levels:?}");
        assert!(min < 0.5, "expected a notch somewhere: {levels:?}");
    }

    #[test]
    fn heavy_feedback_is_bounded() {
        let mut ph = Phaser::new(8);
        let mut peak = 0.0f32;
        for n in 0..96000 {
            let x = if n % 4800 == 0 { 1.0 } else { 0.0 };
            let sweep = 0.5 + 0.5 * (n as f32 / 9600.0).sin();
            peak = peak.max(ph.process(x, sweep, 0.9, 48000.0).abs());
        }
        assert!(peak.is_finite() && peak < 4.0);
    }
}
