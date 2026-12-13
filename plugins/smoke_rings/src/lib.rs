//! # PowerG Smoke Rings
//!
//! An original analog-style delay in the spirit of bucket-brigade pedals: every repeat gets darker
//! and a little softer and more saturated, the repeats wobble gently, and turning TIME glides the
//! pitch like a real analog delay.
//!
//! ```text
//! in ──┬──────────────────────────────────────────────> dry ──┐
//!      └> pre-filter ─> (+) ─> delay line (wobbled) ─> wet ───┴> MIX -> out
//!                        ^                    │
//!                        └ soft clip <─ TONE <┘ (REPEATS)
//! ```
//!
//! Bypass keeps the repeats ringing out (trails) instead of cutting them off.

use nih_plug::prelude::*;
use rage_dsp::{shaper, Biquad, DelayLine, Lfo, OnePole};
use std::sync::atomic::Ordering;
use std::sync::Arc;

mod editor;

const MAX_CHANNELS: usize = 2;
pub const MAX_TIME_MS: f32 = 1000.0;

pub struct SmokeRings {
    params: Arc<SmokeRingsParams>,
    sample_rate: f32,
    channels: Vec<Channel>,
    send: Smoother<f32>,
    /// Smoothed delay time in samples: the slow glide gives the analog pitch bend.
    time_samples: f32,
    glide: f32,
    pub(crate) wet_level: Arc<AtomicF32>,
}

struct Channel {
    line: DelayLine,
    pre: Biquad,
    tone: OnePole,
    low_cut: OnePole,
    lfo: Lfo,
    flutter: Lfo,
}

impl Channel {
    fn new(sr: f32, lfo_phase: f32) -> Self {
        Self {
            line: DelayLine::new((MAX_TIME_MS * 0.001 * sr) as usize + 512),
            pre: Biquad::default(),
            tone: OnePole::default(),
            low_cut: OnePole::default(),
            lfo: Lfo::with_phase(lfo_phase),
            flutter: Lfo::with_phase(lfo_phase * 0.7),
        }
    }
}

#[derive(Params)]
pub struct SmokeRingsParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<nih_plug_egui::EguiState>,
    #[id = "time"]
    pub time: FloatParam,
    #[id = "repeats"]
    pub repeats: FloatParam,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "tone"]
    pub tone: FloatParam,
    #[id = "wobble"]
    pub wobble: FloatParam,
    #[id = "bypass"]
    pub bypass: BoolParam,
}

fn knob_0_10(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 10.0 })
        .with_smoother(SmoothingStyle::Linear(30.0))
        .with_value_to_string(formatters::v2s_f32_rounded(1))
}

impl Default for SmokeRingsParams {
    fn default() -> Self {
        Self {
            editor_state: nih_plug_egui::EguiState::from_size(editor::WIDTH, editor::HEIGHT),
            time: FloatParam::new(
                "Time",
                380.0,
                FloatRange::Skewed { min: 30.0, max: MAX_TIME_MS, factor: FloatRange::skew_factor(-1.0) },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
            repeats: knob_0_10("Repeats", 4.5),
            mix: knob_0_10("Mix", 4.0),
            tone: knob_0_10("Tone", 4.5),
            wobble: knob_0_10("Wobble", 3.0),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
        }
    }
}

impl Default for SmokeRings {
    fn default() -> Self {
        Self {
            params: Arc::new(SmokeRingsParams::default()),
            sample_rate: 48000.0,
            channels: Vec::new(),
            send: Smoother::new(SmoothingStyle::Linear(15.0)),
            time_samples: 0.0,
            glide: 0.0,
            wet_level: Arc::new(AtomicF32::new(0.0)),
        }
    }
}

impl Plugin for SmokeRings {
    const NAME: &'static str = "PowerG Smoke Rings";
    const VENDOR: &'static str = "PowerG RAGE";
    const URL: &'static str = "https://github.com/GurskyG/PowerG_RAGE";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            ..AudioIOLayout::const_default()
        },
    ];
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        editor::create(self.params.clone(), self.wet_level.clone())
    }

    fn initialize(
        &mut self,
        _layout: &AudioIOLayout,
        config: &BufferConfig,
        _ctx: &mut impl InitContext<Self>,
    ) -> bool {
        let sr = config.sample_rate;
        self.sample_rate = sr;
        // Delay memory depends on the sample rate, so (re)allocate here, off the audio thread.
        self.channels = (0..MAX_CHANNELS).map(|i| Channel::new(sr, i as f32 * 0.25)).collect();
        for ch in self.channels.iter_mut() {
            // Bucket-brigade chips need a steep filter before and after the delay.
            ch.pre.set_lowpass(6500.0, 0.7, sr);
            ch.low_cut.set_cutoff(90.0, sr);
            ch.lfo.set_rate(0.55, sr);
            ch.flutter.set_rate(5.3, sr);
        }
        self.glide = (-1.0 / (0.12 * sr)).exp();
        true
    }

    fn reset(&mut self) {
        for ch in self.channels.iter_mut() {
            ch.line.reset();
            ch.pre.reset();
            ch.tone.reset();
            ch.low_cut.reset();
        }
        self.time_samples = self.params.time.value() * 0.001 * self.sample_rate;
        self.send.reset(if self.params.bypass.value() { 0.0 } else { 1.0 });
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let sr = self.sample_rate;
        self.send.set_target(sr, if self.params.bypass.value() { 0.0 } else { 1.0 });
        // Tone: repeats from murky (900 Hz) to clear (5.5 kHz).
        let tone_hz = 900.0 * (5500.0f32 / 900.0).powf(self.params.tone.value() / 10.0);
        for ch in self.channels.iter_mut() {
            ch.tone.set_cutoff(tone_hz, sr);
        }
        let target = self.params.time.value() * 0.001 * sr;
        let mut wet_peak = 0.0f32;

        for mut frame in buffer.iter_samples() {
            let repeats = self.params.repeats.smoothed.next();
            let mix = self.params.mix.smoothed.next() / 10.0;
            let wobble = self.params.wobble.smoothed.next() / 10.0;
            let send = self.send.next();
            self.time_samples = target + self.glide * (self.time_samples - target);

            // 0..10 -> 0..1.05 feedback; above ~9.5 it runs away into (saturated) oscillation.
            let fb = (repeats / 10.0).powf(1.2) * 1.05;
            let depth = wobble * wobble * 0.004 * sr * 0.6; // up to ~2.4 ms of drift
            let flutter_depth = wobble * 0.00012 * sr;

            for (i, sample) in frame.iter_mut().enumerate() {
                let Some(ch) = self.channels.get_mut(i) else { break };
                let dry = *sample;
                let d = self.time_samples + depth * (1.0 + ch.lfo.tick()) + flutter_depth * ch.flutter.tick();
                let delayed = ch.line.read(d);
                let fed = ch.tone.lowpass(ch.low_cut.highpass(delayed));
                let input = ch.pre.process(dry * send);
                // Soft clip in the loop: repeats saturate gently instead of exploding.
                ch.line.write(shaper::soft_clip((input + fed * fb) * 0.9) / 0.9);
                let wet = fed * 1.1;
                wet_peak = wet_peak.max(wet.abs());
                // Dry stays at full level like an analog pedal; trails continue when bypassed.
                *sample = dry + wet * mix * 1.4;
            }
        }
        let prev = self.wet_level.load(Ordering::Relaxed);
        self.wet_level.store(wet_peak.max(prev * 0.9), Ordering::Relaxed);
        ProcessStatus::Normal
    }
}

impl ClapPlugin for SmokeRings {
    const CLAP_ID: &'static str = "com.powerg-rage.smoke-rings";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Warm analog-style delay");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Delay, ClapFeature::Mono, ClapFeature::Stereo];
}

impl Vst3Plugin for SmokeRings {
    const VST3_CLASS_ID: [u8; 16] = *b"PGRageSmokeRings";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Delay];
}

nih_export_clap!(SmokeRings);
nih_export_vst3!(SmokeRings);

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48000.0;

    fn plugin() -> SmokeRings {
        let p = SmokeRings::default();
        for f in [&p.params.repeats, &p.params.mix, &p.params.wobble] {
            rage_test::reset_smoother(f, SR);
        }
        p
    }

    #[test]
    fn processes_chords_cleanly() {
        let input = rage_test::guitar::jazz_chords(SR);
        for channels in [1, 2] {
            let out = rage_test::render(&mut plugin(), &input, channels, SR);
            rage_test::assert_sane(&out);
            assert!(rage_test::peak(&out[0]) < 0.8);
        }
    }

    #[test]
    fn echo_arrives_at_the_set_time() {
        let mut impulse = vec![0.0; 48000];
        impulse[100] = 1.0;
        let out = rage_test::render(&mut plugin(), &impulse, 1, SR);
        // Default 380 ms; look for the first echo near 100 + 18240 samples.
        let expect = 100 + (0.38 * SR) as usize;
        let window = &out[0][expect - 400..expect + 400];
        let before = &out[0][2000..expect - 600];
        assert!(rage_test::peak(window) > 0.05, "no echo: {}", rage_test::peak(window));
        assert!(rage_test::peak(before) < 0.01, "early junk: {}", rage_test::peak(before));
    }

    #[test]
    fn max_repeats_stays_bounded() {
        let p = SmokeRings {
            params: Arc::new(SmokeRingsParams { repeats: knob_0_10("Repeats", 10.0), ..Default::default() }),
            ..Default::default()
        };
        for f in [&p.params.repeats, &p.params.mix, &p.params.wobble] {
            rage_test::reset_smoother(f, SR);
        }
        let mut p = p;
        let mut input = rage_test::guitar::jazz_chords(SR);
        input.extend(std::iter::repeat_n(0.0, (10.0 * SR) as usize));
        let out = rage_test::render(&mut p, &input, 1, SR);
        rage_test::assert_sane(&out);
    }

    /// `RAGE_DEMO=1 cargo test -p smoke_rings demo` writes target/demo/smoke_rings.wav
    #[test]
    fn demo() {
        if std::env::var("RAGE_DEMO").is_err() {
            return;
        }
        let mut input = rage_test::guitar::jazz_chords(SR);
        input.extend(std::iter::repeat_n(0.0, (2.0 * SR) as usize));
        let out = rage_test::render(&mut plugin(), &input, 2, SR);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/demo");
        rage_test::write_wav(&dir.join("smoke_rings.wav"), &out, SR);
    }
}
