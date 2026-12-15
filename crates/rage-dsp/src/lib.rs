//! Shared DSP building blocks for PowerG RAGE plugins.
//!
//! Everything here is plain Rust with no dependency on the plugin framework, so it can be unit
//! tested with `cargo test -p rage-dsp` and reused by every pedal and amp.
//!
//! Real-time rule: nothing in a `process`/`tick` method allocates, locks or does I/O. All memory is
//! reserved in `new()`/`set_sample_rate()`/`reset()`, which run off the audio thread.

pub mod cab;
pub mod convolver;
pub mod delay;
pub mod filters;
pub mod gate;
pub mod ir;
pub mod meter;
pub mod oversample;
pub mod phaser;
pub mod pitch;
pub mod reverb;
pub mod shaper;

pub use convolver::Convolver;
pub use delay::{DelayLine, Lfo};
pub use filters::{Biquad, DcBlocker, OnePole};
pub use gate::NoiseGate;
pub use meter::{pan_gains, SampleTap};
pub use oversample::Oversampler;
pub use phaser::Phaser;
pub use pitch::{Note, PitchDetector};
pub use reverb::Fdn;

/// Convert decibels to linear gain.
#[inline]
pub fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db * 0.05)
}

/// Convert linear gain to decibels (floored at -100 dB).
#[inline]
pub fn gain_to_db(gain: f32) -> f32 {
    20.0 * gain.max(1e-5).log10()
}
