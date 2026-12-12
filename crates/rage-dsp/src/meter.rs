//! Lock-free sample tap so a UI can show a spectrum or scope of what the audio thread plays.
//!
//! The audio thread [`SampleTap::push`]es samples (relaxed atomic stores, no allocation); the GUI
//! thread copies the most recent samples out with [`SampleTap::snapshot`]. Torn reads only show up
//! as a frame of slightly wrong analyser bars, which is fine for display.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

pub struct SampleTap {
    buf: Vec<AtomicU32>,
    mask: usize,
    pos: AtomicUsize,
}

impl SampleTap {
    /// `len` is rounded up to a power of two.
    pub fn new(len: usize) -> Self {
        let len = len.next_power_of_two();
        Self { buf: (0..len).map(|_| AtomicU32::new(0)).collect(), mask: len - 1, pos: AtomicUsize::new(0) }
    }

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    /// Audio thread: append one sample.
    #[inline]
    pub fn push(&self, x: f32) {
        let p = self.pos.load(Ordering::Relaxed);
        self.buf[p & self.mask].store(x.to_bits(), Ordering::Relaxed);
        self.pos.store(p.wrapping_add(1), Ordering::Relaxed);
    }

    /// GUI thread: copy the newest `out.len()` samples, oldest first.
    pub fn snapshot(&self, out: &mut [f32]) {
        let n = out.len().min(self.buf.len());
        let end = self.pos.load(Ordering::Relaxed);
        for (i, o) in out.iter_mut().take(n).enumerate() {
            let idx = end.wrapping_sub(n).wrapping_add(i) & self.mask;
            *o = f32::from_bits(self.buf[idx].load(Ordering::Relaxed));
        }
    }
}

/// Constant-power pan: `pan` in -1 (left) ..1 (right) to (left gain, right gain). Centre is
/// -3 dB on each side.
#[inline]
pub fn pan_gains(pan: f32) -> (f32, f32) {
    let a = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
    (a.cos(), a.sin())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_returns_latest_samples_in_order() {
        let t = SampleTap::new(8);
        for i in 0..20 {
            t.push(i as f32);
        }
        let mut out = [0.0; 4];
        t.snapshot(&mut out);
        assert_eq!(out, [16.0, 17.0, 18.0, 19.0]);
    }

    #[test]
    fn pan_is_constant_power() {
        for p in [-1.0, -0.3, 0.0, 0.5, 1.0] {
            let (l, r) = pan_gains(p);
            assert!((l * l + r * r - 1.0).abs() < 1e-5);
        }
        assert!(pan_gains(-1.0).1.abs() < 1e-6);
        assert!(pan_gains(1.0).0.abs() < 1e-6);
    }
}
