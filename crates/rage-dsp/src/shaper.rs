//! Waveshapers: the static non-linear curves that make drive, crunch and fire.
//!
//! These are *original* curves tuned by ear for metal tones, not models of any specific product.
//! Run them inside an [`crate::Oversampler`] so their harmonics do not alias.

/// Fast tanh-like soft clipper (Padé approximation), smooth and symmetric. Output in [-1, 1].
#[inline]
pub fn soft_clip(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    let x2 = x * x;
    x * (27.0 + x2) / (27.0 + 9.0 * x2)
}

/// Hard-ish clipper with a rounded knee. `knee` in (0, 1]: smaller is harder.
#[inline]
pub fn rounded_hard_clip(x: f32, knee: f32) -> f32 {
    let k = knee.clamp(0.05, 1.0);
    let a = x.abs();
    let lim = 1.0 - k;
    if a <= lim {
        x
    } else {
        x.signum() * (lim + k * soft_clip((a - lim) / k))
    }
}

/// Asymmetric "diode pair" clipper: the positive half clips earlier and harder than the negative
/// half, which adds even harmonics (the warm, singing part of an overdrive).
#[inline]
pub fn diode_asym(x: f32) -> f32 {
    if x >= 0.0 {
        soft_clip(x * 1.25) / 1.0
    } else {
        soft_clip(x * 0.85) * 0.92
    }
}

/// Tube-ish gain stage curve. `bias` shifts the operating point (0 = symmetric, 0.1..0.4 =
/// increasingly asymmetric). The output is offset-corrected so silence stays silent, though a
/// DC blocker after a chain of these is still a good idea.
#[inline]
pub fn triode(x: f32, bias: f32) -> f32 {
    let v = x + bias;
    // Positive swing (grid conduction) saturates sooner than the negative swing (cutoff).
    let shape = |v: f32| {
        if v >= 0.0 {
            soft_clip(v * 1.4) / 1.4 * 1.15
        } else {
            soft_clip(v * 0.75) / 0.75 * 0.95
        }
    };
    shape(v) - shape(bias)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapers_are_bounded_and_zero_at_zero() {
        for f in [soft_clip as fn(f32) -> f32, diode_asym, |x| triode(x, 0.2), |x| rounded_hard_clip(x, 0.3)] {
            assert!(f(0.0).abs() < 1e-6);
            for i in -1000..=1000 {
                let x = i as f32 * 0.05;
                let y = f(x);
                assert!(y.is_finite() && y.abs() <= 2.0, "x={x} y={y}");
            }
        }
    }

    #[test]
    fn soft_clip_is_monotonic() {
        let mut prev = soft_clip(-10.0);
        for i in -999..=1000 {
            let y = soft_clip(i as f32 * 0.01);
            assert!(y >= prev - 1e-6);
            prev = y;
        }
    }
}
