//! Delay lines with fractional (interpolated) reads, and a sine LFO for modulation.

/// Circular delay buffer. Allocates in `new()`; `write`/`read` never allocate.
pub struct DelayLine {
    buf: Vec<f32>,
    mask: usize,
    pos: usize,
}

impl DelayLine {
    /// A line that can delay by up to `max_samples`.
    pub fn new(max_samples: usize) -> Self {
        let len = (max_samples + 4).next_power_of_two();
        Self { buf: vec![0.0; len], mask: len - 1, pos: 0 }
    }

    /// Longest delay this line supports, in samples.
    pub fn capacity(&self) -> usize {
        self.buf.len() - 4
    }

    pub fn reset(&mut self) {
        self.buf.fill(0.0);
    }

    /// Push one sample. Call once per sample, after reading.
    #[inline]
    pub fn write(&mut self, x: f32) {
        self.pos = (self.pos + 1) & self.mask;
        self.buf[self.pos] = x;
    }

    /// Sample written `delay` samples ago (integer).
    #[inline]
    pub fn tap(&self, delay: usize) -> f32 {
        self.buf[(self.pos.wrapping_sub(delay)) & self.mask]
    }

    /// Read `delay` samples back with cubic (Hermite) interpolation. `delay` >= 1.
    #[inline]
    pub fn read(&self, delay: f32) -> f32 {
        let d = delay.clamp(1.0, self.capacity() as f32 - 2.0);
        let i = d.floor() as usize;
        let f = d - i as f32;
        let xm1 = self.tap(i - 1);
        let x0 = self.tap(i);
        let x1 = self.tap(i + 1);
        let x2 = self.tap(i + 2);
        let c1 = 0.5 * (x1 - xm1);
        let c2 = xm1 - 2.5 * x0 + 2.0 * x1 - 0.5 * x2;
        let c3 = 0.5 * (x2 - xm1) + 1.5 * (x0 - x1);
        ((c3 * f + c2) * f + c1) * f + x0
    }
}

/// Sine LFO.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lfo {
    phase: f32,
    inc: f32,
}

impl Lfo {
    pub fn with_phase(phase: f32) -> Self {
        Self { phase: phase.rem_euclid(1.0), inc: 0.0 }
    }

    pub fn set_rate(&mut self, hz: f32, sr: f32) {
        self.inc = hz / sr;
    }

    /// Advance one sample and return the value in -1..1.
    #[inline]
    pub fn tick(&mut self) -> f32 {
        self.phase += self.inc;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        (self.phase * std::f32::consts::TAU).sin()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_and_fractional_reads() {
        let mut d = DelayLine::new(100);
        for i in 0..50 {
            d.write(i as f32);
        }
        assert_eq!(d.tap(0), 49.0);
        assert_eq!(d.tap(10), 39.0);
        assert!((d.read(10.5) - 38.5).abs() < 1e-4);
    }
}
