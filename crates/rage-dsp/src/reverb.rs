//! Stereo feedback-delay-network reverb: input diffusion, 8 modulated delay lines mixed by a
//! Hadamard matrix, per-line damping and RT60-based decay. Wet output only.

#![allow(clippy::needless_range_loop)]

use crate::delay::{DelayLine, Lfo};
use crate::filters::OnePole;

const LINES: usize = 8;
/// Base line lengths in milliseconds (mutually prime-ish so the echoes don't line up).
const BASE_MS: [f32; LINES] = [29.7, 37.1, 41.1, 43.7, 53.3, 59.9, 67.7, 73.1];
const DIFFUSER_MS: [f32; 4] = [4.7, 3.6, 12.7, 9.3];
const MAX_SIZE: f32 = 1.6;
const MOD_MS: f32 = 0.35;

struct Allpass {
    line: DelayLine,
    len: usize,
}

impl Allpass {
    #[inline]
    fn process(&mut self, x: f32, g: f32) -> f32 {
        let d = self.line.tap(self.len - 1);
        let v = x + g * d;
        self.line.write(v);
        d - g * v
    }
}

pub struct Fdn {
    sr: f32,
    lines: Vec<DelayLine>,
    lengths: [f32; LINES],
    gains: [f32; LINES],
    damp: [OnePole; LINES],
    lfos: [Lfo; LINES],
    diffusers: Vec<Allpass>,
    state: [f32; LINES],
}

impl Fdn {
    /// Allocates all delay memory for the largest size. Call off the audio thread.
    pub fn new(sr: f32) -> Self {
        let max = |ms: f32| ((ms * MAX_SIZE + MOD_MS * 2.0) * 0.001 * sr) as usize + 8;
        let mut lfos = [Lfo::default(); LINES];
        for (i, l) in lfos.iter_mut().enumerate() {
            *l = Lfo::with_phase(i as f32 / LINES as f32);
            l.set_rate(0.13 + 0.07 * i as f32, sr);
        }
        let mut f = Self {
            sr,
            lines: BASE_MS.iter().map(|&ms| DelayLine::new(max(ms))).collect(),
            lengths: [0.0; LINES],
            gains: [0.0; LINES],
            damp: [OnePole::default(); LINES],
            lfos,
            diffusers: DIFFUSER_MS
                .iter()
                .map(|&ms| {
                    let len = (ms * 0.001 * sr) as usize;
                    Allpass { line: DelayLine::new(len + 2), len: len.max(2) }
                })
                .collect(),
            state: [0.0; LINES],
        };
        f.set_params(1.0, 2.5, 6000.0);
        f
    }

    /// `size` 0.3..1.6 scales the room, `decay_s` is RT60 in seconds, `damping_hz` is where the
    /// tail's highs start to fade.
    pub fn set_params(&mut self, size: f32, decay_s: f32, damping_hz: f32) {
        let size = size.clamp(0.3, MAX_SIZE);
        let rt60 = decay_s.max(0.05);
        for i in 0..LINES {
            let len = BASE_MS[i] * size * 0.001 * self.sr;
            self.lengths[i] = len;
            self.gains[i] = 10f32.powf(-3.0 * len / (rt60 * self.sr));
            self.damp[i].set_cutoff(damping_hz, self.sr);
        }
    }

    pub fn reset(&mut self) {
        self.lines.iter_mut().for_each(DelayLine::reset);
        self.diffusers.iter_mut().for_each(|a| a.line.reset());
        self.damp.iter_mut().for_each(OnePole::reset);
        self.state = [0.0; LINES];
    }

    /// Feed a stereo input, get the wet stereo reverb.
    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let mut x = 0.5 * (l + r);
        for a in self.diffusers.iter_mut() {
            x = a.process(x, 0.6);
        }
        let side = 0.5 * (l - r);

        // Read every line (modulated), damp and scale by its decay gain.
        let mod_depth = MOD_MS * 0.001 * self.sr;
        let mut v = [0.0f32; LINES];
        for i in 0..LINES {
            let d = self.lengths[i] + mod_depth * (1.0 + self.lfos[i].tick());
            v[i] = self.damp[i].lowpass(self.lines[i].read(d)) * self.gains[i];
        }
        let out_l = v[0] - v[1] + v[2] - v[3] + v[4] - v[5] + v[6] - v[7];
        let out_r = v[0] + v[1] - v[2] - v[3] + v[4] + v[5] - v[6] - v[7];

        hadamard8(&mut v);
        for i in 0..LINES {
            let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
            self.lines[i].write(v[i] + x * sign + side * if i < 4 { 0.5 } else { -0.5 });
        }
        self.state = v;
        (out_l * 0.35, out_r * 0.35)
    }
}

/// In-place orthonormal 8-point Hadamard transform.
#[inline]
fn hadamard8(v: &mut [f32; LINES]) {
    let mut h = 1;
    while h < LINES {
        let mut i = 0;
        while i < LINES {
            for j in i..i + h {
                let (a, b) = (v[j], v[j + h]);
                v[j] = a + b;
                v[j + h] = a - b;
            }
            i += h * 2;
        }
        h *= 2;
    }
    let s = 1.0 / (LINES as f32).sqrt();
    v.iter_mut().for_each(|x| *x *= s);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn energy(f: &mut Fdn, n: usize) -> f32 {
        (0..n).map(|_| f.process(0.0, 0.0)).map(|(l, r)| l * l + r * r).sum()
    }

    #[test]
    fn tail_decays_and_stays_finite() {
        let sr = 48000.0;
        let mut f = Fdn::new(sr);
        f.set_params(1.0, 1.0, 8000.0);
        f.process(1.0, 1.0);
        let early = energy(&mut f, 24000);
        let late = energy(&mut f, 24000);
        assert!(early > 0.0 && early.is_finite());
        // RT60 of 1 s: half a second later the energy should be far lower (about -30 dB).
        assert!(late < early * 0.05, "early {early} late {late}");
    }

    #[test]
    fn long_decay_is_stable() {
        let mut f = Fdn::new(44100.0);
        f.set_params(MAX_SIZE, 20.0, 12000.0);
        for i in 0..44100 * 5 {
            let x = if i % 4410 == 0 { 1.0 } else { 0.0 };
            let (l, r) = f.process(x, x);
            assert!(l.abs() < 10.0 && r.abs() < 10.0);
        }
    }
}
