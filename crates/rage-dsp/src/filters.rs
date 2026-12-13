//! Linear filters: RBJ-cookbook biquads, one-pole filters and a DC blocker.

use std::f32::consts::PI;

/// Transposed direct form II biquad. Coefficients follow the RBJ Audio EQ Cookbook.
#[derive(Clone, Copy, Debug)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Default for Biquad {
    fn default() -> Self {
        Self::identity()
    }
}

impl Biquad {
    /// A filter that passes audio through unchanged.
    pub const fn identity() -> Self {
        Self { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: 0.0, z2: 0.0 }
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    /// Take `other`'s coefficients, keeping this filter's state (for click-free retuning when a
    /// filter is designed elsewhere, e.g. by a function shared with the UI).
    pub fn copy_coefficients(&mut self, other: &Biquad) {
        (self.b0, self.b1, self.b2, self.a1, self.a2) = (other.b0, other.b1, other.b2, other.a1, other.a2);
    }

    fn set(&mut self, b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) {
        let inv = 1.0 / a0;
        self.b0 = b0 * inv;
        self.b1 = b1 * inv;
        self.b2 = b2 * inv;
        self.a1 = a1 * inv;
        self.a2 = a2 * inv;
    }

    fn omega(freq: f32, sr: f32) -> (f32, f32) {
        let w = 2.0 * PI * (freq.clamp(1.0, sr * 0.49) / sr);
        (w.sin(), w.cos())
    }

    /// Design from an analog prototype H(s) = (b0 + b1 s + b2 s^2) / (a0 + a1 s + a2 s^2) with the
    /// bilinear transform. This is how circuit-derived filters (tone stacks, coupling networks,
    /// op-amp stages worked out from a schematic's R and C values) become digital. First-order
    /// networks just leave `b[2]` and `a[2]` at zero.
    pub fn set_analog(&mut self, b: [f64; 3], a: [f64; 3], sr: f32) {
        let k = 2.0 * sr as f64;
        let k2 = k * k;
        let z = |c: [f64; 3]| (c[0] + c[1] * k + c[2] * k2, 2.0 * c[0] - 2.0 * c[2] * k2, c[0] - c[1] * k + c[2] * k2);
        let (b0, b1, b2) = z(b);
        let (a0, a1, a2) = z(a);
        self.set(b0 as f32, b1 as f32, b2 as f32, a0 as f32, a1 as f32, a2 as f32);
    }

    pub fn set_lowpass(&mut self, freq: f32, q: f32, sr: f32) {
        let (s, c) = Self::omega(freq, sr);
        let alpha = s / (2.0 * q);
        self.set((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0, 1.0 + alpha, -2.0 * c, 1.0 - alpha);
    }

    pub fn set_highpass(&mut self, freq: f32, q: f32, sr: f32) {
        let (s, c) = Self::omega(freq, sr);
        let alpha = s / (2.0 * q);
        self.set((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0, 1.0 + alpha, -2.0 * c, 1.0 - alpha);
    }

    /// Constant 0 dB peak gain band-pass.
    pub fn set_bandpass(&mut self, freq: f32, q: f32, sr: f32) {
        let (s, c) = Self::omega(freq, sr);
        let alpha = s / (2.0 * q);
        self.set(alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * c, 1.0 - alpha);
    }

    pub fn set_peaking(&mut self, freq: f32, q: f32, gain_db: f32, sr: f32) {
        let (s, c) = Self::omega(freq, sr);
        let a = 10f32.powf(gain_db / 40.0);
        let alpha = s / (2.0 * q);
        self.set(1.0 + alpha * a, -2.0 * c, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * c, 1.0 - alpha / a);
    }

    pub fn set_low_shelf(&mut self, freq: f32, q: f32, gain_db: f32, sr: f32) {
        let (s, c) = Self::omega(freq, sr);
        let a = 10f32.powf(gain_db / 40.0);
        let alpha = s / (2.0 * q);
        let k = 2.0 * a.sqrt() * alpha;
        self.set(
            a * ((a + 1.0) - (a - 1.0) * c + k),
            2.0 * a * ((a - 1.0) - (a + 1.0) * c),
            a * ((a + 1.0) - (a - 1.0) * c - k),
            (a + 1.0) + (a - 1.0) * c + k,
            -2.0 * ((a - 1.0) + (a + 1.0) * c),
            (a + 1.0) + (a - 1.0) * c - k,
        );
    }

    pub fn set_high_shelf(&mut self, freq: f32, q: f32, gain_db: f32, sr: f32) {
        let (s, c) = Self::omega(freq, sr);
        let a = 10f32.powf(gain_db / 40.0);
        let alpha = s / (2.0 * q);
        let k = 2.0 * a.sqrt() * alpha;
        self.set(
            a * ((a + 1.0) + (a - 1.0) * c + k),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * c),
            a * ((a + 1.0) + (a - 1.0) * c - k),
            (a + 1.0) - (a - 1.0) * c + k,
            2.0 * ((a - 1.0) - (a + 1.0) * c),
            (a + 1.0) - (a - 1.0) * c - k,
        );
    }

    /// Magnitude response in dB at `freq`, handy for tests and for drawing EQ curves in a UI.
    pub fn magnitude_db(&self, freq: f32, sr: f32) -> f32 {
        let w = 2.0 * PI * freq / sr;
        let (c1, s1) = (w.cos(), -w.sin());
        let (c2, s2) = ((2.0 * w).cos(), -(2.0 * w).sin());
        let nr = self.b0 + self.b1 * c1 + self.b2 * c2;
        let ni = self.b1 * s1 + self.b2 * s2;
        let dr = 1.0 + self.a1 * c1 + self.a2 * c2;
        let di = self.a1 * s1 + self.a2 * s2;
        10.0 * ((nr * nr + ni * ni) / (dr * dr + di * di)).max(1e-12).log10()
    }
}

/// One-pole low-pass / high-pass (6 dB/oct). Cheap and great for "tight" pre-filters and smoothing.
#[derive(Clone, Copy, Debug, Default)]
pub struct OnePole {
    a: f32,
    z: f32,
}

impl OnePole {
    pub fn set_cutoff(&mut self, freq: f32, sr: f32) {
        self.a = (-2.0 * PI * freq.clamp(1.0, sr * 0.49) / sr).exp();
    }

    #[inline]
    pub fn lowpass(&mut self, x: f32) -> f32 {
        self.z = x + self.a * (self.z - x);
        self.z
    }

    #[inline]
    pub fn highpass(&mut self, x: f32) -> f32 {
        x - self.lowpass(x)
    }

    pub fn reset(&mut self) {
        self.z = 0.0;
    }
}

/// Removes DC offset, which asymmetric clipping stages create.
#[derive(Clone, Copy, Debug)]
pub struct DcBlocker {
    r: f32,
    x1: f32,
    y1: f32,
}

impl Default for DcBlocker {
    fn default() -> Self {
        Self { r: 0.995, x1: 0.0, y1: 0.0 }
    }
}

impl DcBlocker {
    /// Corner around 10 Hz at the given sample rate.
    pub fn set_sample_rate(&mut self, sr: f32) {
        self.r = 1.0 - (2.0 * PI * 10.0 / sr);
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = x - self.x1 + self.r * self.y1;
        self.x1 = x;
        self.y1 = y;
        y
    }

    pub fn reset(&mut self) {
        self.x1 = 0.0;
        self.y1 = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analog_design_matches_the_prototype() {
        // RC low-pass at 1 kHz: 1 / (1 + s RC). -3 dB at the corner, unity at DC.
        let sr = 48000.0;
        let rc = 1.0 / (2.0 * std::f64::consts::PI * 1000.0);
        let mut f = Biquad::default();
        f.set_analog([1.0, 0.0, 0.0], [1.0, rc, 0.0], sr);
        assert!(f.magnitude_db(20.0, sr).abs() < 0.05);
        assert!((f.magnitude_db(1000.0, sr) + 3.0).abs() < 0.2);
        // Second-order: a constant passes unchanged.
        f.set_analog([2.0, 2.0e-4, 1.0e-8], [1.0, 1.0e-4, 0.5e-8], sr);
        assert!((f.magnitude_db(10.0, sr) - 6.02).abs() < 0.1);
    }

    #[test]
    fn lowpass_passes_low_and_cuts_high() {
        let mut f = Biquad::default();
        f.set_lowpass(1000.0, 0.707, 48000.0);
        assert!(f.magnitude_db(100.0, 48000.0).abs() < 0.1);
        assert!(f.magnitude_db(10000.0, 48000.0) < -30.0);
    }

    #[test]
    fn peaking_hits_requested_gain() {
        let mut f = Biquad::default();
        f.set_peaking(800.0, 1.0, 6.0, 48000.0);
        assert!((f.magnitude_db(800.0, 48000.0) - 6.0).abs() < 0.05);
    }

    #[test]
    fn dc_blocker_removes_dc() {
        let mut d = DcBlocker::default();
        d.set_sample_rate(48000.0);
        let mut y = 0.0;
        for _ in 0..48000 {
            y = d.process(1.0);
        }
        assert!(y.abs() < 1e-3);
    }
}
