//! Polyphase FIR oversampling. Wrap any non-linear processing in [`Oversampler::process`] so the
//! harmonics it creates above Nyquist are filtered out instead of folding back as aliasing.

use std::f64::consts::PI;

/// Up- and down-samples by an integer factor with a linear-phase windowed-sinc filter.
pub struct Oversampler {
    factor: usize,
    taps_per_phase: usize,
    /// `up[k]` is the polyphase branch that produces sub-sample `k`, already scaled by `factor`.
    up: Vec<Vec<f32>>,
    /// Full prototype filter for decimation.
    down: Vec<f32>,
    up_hist: Vec<f32>,
    up_pos: usize,
    down_hist: Vec<f32>,
    down_pos: usize,
    scratch: Vec<f32>,
}

impl Oversampler {
    /// `factor` is 1 (bypass), 2, 4 or 8. `taps_per_phase` trades quality for CPU; 16 is a good
    /// default (about 80 dB of image rejection).
    pub fn new(factor: usize, taps_per_phase: usize) -> Self {
        let factor = factor.max(1);
        let taps_per_phase = taps_per_phase.max(2);
        let len = factor * taps_per_phase;
        let proto = design_lowpass(len, 0.45 / factor as f64);

        let up =
            (0..factor).map(|k| (0..taps_per_phase).map(|j| proto[k + j * factor] * factor as f32).collect()).collect();

        Self {
            factor,
            taps_per_phase,
            up,
            down: proto,
            up_hist: vec![0.0; taps_per_phase * 2],
            up_pos: 0,
            down_hist: vec![0.0; len * 2],
            down_pos: 0,
            scratch: vec![0.0; factor],
        }
    }

    pub fn factor(&self) -> usize {
        self.factor
    }

    /// Group delay of the up+down filter pair, in base-rate samples. Report this to the host.
    pub fn latency(&self) -> u32 {
        if self.factor == 1 {
            0
        } else {
            ((self.down.len() - 1) as f32 / self.factor as f32).round() as u32
        }
    }

    pub fn reset(&mut self) {
        self.up_hist.fill(0.0);
        self.down_hist.fill(0.0);
        self.up_pos = 0;
        self.down_pos = 0;
    }

    /// Upsample one input sample, run `f` on every high-rate sample, then downsample back.
    #[inline]
    pub fn process(&mut self, x: f32, mut f: impl FnMut(f32) -> f32) -> f32 {
        if self.factor == 1 {
            return f(x);
        }

        // Push into the upsampler history (doubled ring buffer: newest first, contiguous slice).
        let p = self.taps_per_phase;
        self.up_pos = if self.up_pos == 0 { p - 1 } else { self.up_pos - 1 };
        self.up_hist[self.up_pos] = x;
        self.up_hist[self.up_pos + p] = x;
        let hist = &self.up_hist[self.up_pos..self.up_pos + p];

        for (k, branch) in self.up.iter().enumerate() {
            let mut acc = 0.0;
            for (c, h) in branch.iter().zip(hist) {
                acc += c * h;
            }
            self.scratch[k] = f(acc);
        }

        // Feed high-rate samples into the decimator; only the last one needs a full dot product.
        let len = self.down.len();
        for k in 0..self.factor {
            self.down_pos = if self.down_pos == 0 { len - 1 } else { self.down_pos - 1 };
            let v = self.scratch[k];
            self.down_hist[self.down_pos] = v;
            self.down_hist[self.down_pos + len] = v;
        }
        let hist = &self.down_hist[self.down_pos..self.down_pos + len];
        let mut acc = 0.0;
        for (c, h) in self.down.iter().zip(hist) {
            acc += c * h;
        }
        acc
    }
}

/// Kaiser-windowed sinc low-pass. `cutoff` is normalised to the (high) sample rate, 0..0.5.
fn design_lowpass(len: usize, cutoff: f64) -> Vec<f32> {
    let beta = 8.0;
    let m = (len - 1) as f64;
    let i0_beta = bessel_i0(beta);
    let mut h: Vec<f64> = (0..len)
        .map(|n| {
            let t = n as f64 - m / 2.0;
            let sinc = if t == 0.0 { 2.0 * cutoff } else { (2.0 * PI * cutoff * t).sin() / (PI * t) };
            let r = 2.0 * n as f64 / m - 1.0;
            let w = bessel_i0(beta * (1.0 - r * r).max(0.0).sqrt()) / i0_beta;
            sinc * w
        })
        .collect();
    let sum: f64 = h.iter().sum();
    h.iter_mut().for_each(|v| *v /= sum);
    h.into_iter().map(|v| v as f32).collect()
}

pub(crate) fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let half = x / 2.0;
    for k in 1..50 {
        term *= (half / k as f64) * (half / k as f64);
        sum += term;
        if term < 1e-12 * sum {
            break;
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_passthrough_has_unity_gain_after_latency() {
        let mut os = Oversampler::new(4, 16);
        let sr = 48000.0;
        let freq = 1000.0;
        let n = 4800;
        let out: Vec<f32> =
            (0..n).map(|i| os.process((2.0 * std::f32::consts::PI * freq * i as f32 / sr).sin(), |v| v)).collect();
        let peak = out[n / 2..].iter().fold(0.0f32, |a, &b| a.max(b.abs()));
        assert!((peak - 1.0).abs() < 0.02, "peak {peak}");
    }

    #[test]
    fn reported_latency_matches_impulse_peak() {
        let mut os = Oversampler::new(4, 16);
        let out: Vec<f32> = (0..200).map(|i| os.process(if i == 0 { 1.0 } else { 0.0 }, |v| v)).collect();
        let peak_idx = out.iter().enumerate().max_by(|a, b| a.1.partial_cmp(b.1).unwrap()).unwrap().0;
        assert!((peak_idx as i32 - os.latency() as i32).abs() <= 1, "peak {peak_idx} lat {}", os.latency());
    }
}
