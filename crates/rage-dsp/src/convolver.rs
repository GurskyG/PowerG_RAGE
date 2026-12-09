//! Uniformly partitioned FFT convolution (overlap-save) for cabinet impulse responses.
//!
//! Build a [`Convolver`] off the audio thread (it allocates), then call [`Convolver::process`]
//! per sample on the audio thread (it never allocates). Latency is [`Convolver::BLOCK`] samples.

use realfft::num_complex::Complex32;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::sync::Arc;

pub struct Convolver {
    fft: Arc<dyn RealToComplex<f32>>,
    ifft: Arc<dyn ComplexToReal<f32>>,
    /// IR partitions in the frequency domain.
    ir_parts: Vec<Vec<Complex32>>,
    /// Frequency-domain delay line of past input blocks (ring buffer).
    fdl: Vec<Vec<Complex32>>,
    fdl_pos: usize,
    /// Last 2*BLOCK input samples (time domain).
    in_window: Vec<f32>,
    in_fill: usize,
    out_block: Vec<f32>,
    acc: Vec<Complex32>,
    time_buf: Vec<f32>,
    fft_scratch: Vec<Complex32>,
    ifft_scratch: Vec<Complex32>,
}

impl Convolver {
    pub const BLOCK: usize = 64;

    /// Create a convolver for `ir` (already at the host sample rate). Allocates.
    pub fn new(ir: &[f32]) -> Self {
        let b = Self::BLOCK;
        let n = 2 * b;
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(n);
        let ifft = planner.plan_fft_inverse(n);
        let bins = n / 2 + 1;

        let ir = if ir.is_empty() { &[1.0][..] } else { ir };
        let parts = ir.len().div_ceil(b);
        let mut fft_scratch = fft.make_scratch_vec();
        let ir_parts = (0..parts)
            .map(|p| {
                let mut t = vec![0.0f32; n];
                let chunk = &ir[p * b..((p + 1) * b).min(ir.len())];
                t[..chunk.len()].copy_from_slice(chunk);
                let mut spec = vec![Complex32::default(); bins];
                fft.process_with_scratch(&mut t, &mut spec, &mut fft_scratch).unwrap();
                spec
            })
            .collect();

        Self {
            ifft_scratch: ifft.make_scratch_vec(),
            fft_scratch,
            fft,
            ifft,
            ir_parts,
            fdl: vec![vec![Complex32::default(); bins]; parts],
            fdl_pos: 0,
            in_window: vec![0.0; n],
            in_fill: 0,
            out_block: vec![0.0; b],
            acc: vec![Complex32::default(); bins],
            time_buf: vec![0.0; n],
        }
    }

    pub fn latency(&self) -> u32 {
        Self::BLOCK as u32
    }

    pub fn reset(&mut self) {
        self.fdl.iter_mut().for_each(|s| s.fill(Complex32::default()));
        self.in_window.fill(0.0);
        self.out_block.fill(0.0);
        self.in_fill = 0;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let b = Self::BLOCK;
        let y = self.out_block[self.in_fill];
        self.in_window[b + self.in_fill] = x;
        self.in_fill += 1;
        if self.in_fill == b {
            self.in_fill = 0;
            self.run_block();
        }
        y
    }

    fn run_block(&mut self) {
        let b = Self::BLOCK;
        let n = 2 * b;
        let parts = self.ir_parts.len();

        // FFT the current 2B window into the delay line slot.
        self.fdl_pos = if self.fdl_pos == 0 { parts - 1 } else { self.fdl_pos - 1 };
        self.time_buf.copy_from_slice(&self.in_window);
        self.fft.process_with_scratch(&mut self.time_buf, &mut self.fdl[self.fdl_pos], &mut self.fft_scratch).unwrap();

        // Multiply-accumulate every partition with its matching past input block.
        self.acc.fill(Complex32::default());
        for (k, h) in self.ir_parts.iter().enumerate() {
            let x = &self.fdl[(self.fdl_pos + k) % parts];
            for ((a, xv), hv) in self.acc.iter_mut().zip(x).zip(h) {
                *a += xv * hv;
            }
        }

        // Inverse FFT. DC and Nyquist bins must be real for the inverse real FFT.
        self.acc[0].im = 0.0;
        self.acc[b].im = 0.0;
        self.ifft.process_with_scratch(&mut self.acc, &mut self.time_buf, &mut self.ifft_scratch).unwrap();
        let norm = 1.0 / n as f32;
        for (o, t) in self.out_block.iter_mut().zip(&self.time_buf[b..]) {
            *o = t * norm;
        }

        // Slide the input window by one block.
        self.in_window.copy_within(b.., 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_direct_convolution() {
        let ir: Vec<f32> = (0..300).map(|i| ((i as f32 * 0.37).sin()) * (-(i as f32) / 80.0).exp()).collect();
        let input: Vec<f32> = (0..1000).map(|i| ((i * 7919) % 101) as f32 / 50.0 - 1.0).collect();
        let mut conv = Convolver::new(&ir);
        let out: Vec<f32> = input.iter().map(|&x| conv.process(x)).collect();
        let lat = conv.latency() as usize;
        for n in 0..(1000 - lat) {
            let mut d = 0.0;
            for (k, h) in ir.iter().enumerate() {
                if n >= k {
                    d += h * input[n - k];
                }
            }
            assert!((out[n + lat] - d).abs() < 1e-3, "n={n} got {} want {d}", out[n + lat]);
        }
    }
}
