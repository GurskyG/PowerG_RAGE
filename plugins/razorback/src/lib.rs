//! # PowerG Razorback
//!
//! A tight overdrive built to sit in front of a high-gain amp. Signal flow per channel:
//!
//! ```text
//! in -> TIGHT high-pass -> mid push (+6 dB @ 1.1 kHz) -> DRIVE gain
//!    -> [4x oversampled clipper: SMOOTH (asymmetric diodes) or RAZOR (hard knee)]
//!    -> DC blocker -> TONE low-pass -> anti-fizz low-pass -> LEVEL -> out
//! ```
//!
//! The circuit is an original design, not a model of an existing pedal.

use nih_plug::prelude::*;
use rage_dsp::{shaper, Biquad, DcBlocker, Oversampler};
use std::sync::Arc;

mod editor;

const MAX_CHANNELS: usize = 2;
const DRY_DELAY_MAX: usize = 128;

pub struct Razorback {
    params: Arc<RazorbackParams>,
    sample_rate: f32,
    channels: Vec<ChannelState>,
    bypass_mix: Smoother<f32>,
    latency: usize,
    /// Output level for the UI LED (linear peak, decays).
    pub(crate) out_level: Arc<AtomicF32>,
    filter_countdown: u32,
}

struct ChannelState {
    tight: Biquad,
    push: Biquad,
    os: Oversampler,
    dc: DcBlocker,
    tone: Biquad,
    fizz: Biquad,
    dry: [f32; DRY_DELAY_MAX],
    dry_pos: usize,
}

impl ChannelState {
    fn new() -> Self {
        Self {
            tight: Biquad::default(),
            push: Biquad::default(),
            os: Oversampler::new(4, 16),
            dc: DcBlocker::default(),
            tone: Biquad::default(),
            fizz: Biquad::default(),
            dry: [0.0; DRY_DELAY_MAX],
            dry_pos: 0,
        }
    }

    fn reset(&mut self) {
        self.tight.reset();
        self.push.reset();
        self.os.reset();
        self.dc.reset();
        self.tone.reset();
        self.fizz.reset();
        self.dry = [0.0; DRY_DELAY_MAX];
    }
}

#[derive(Params)]
pub struct RazorbackParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<nih_plug_egui::EguiState>,

    #[id = "drive"]
    pub drive: FloatParam,
    #[id = "tone"]
    pub tone: FloatParam,
    #[id = "level"]
    pub level: FloatParam,
    #[id = "tight"]
    pub tight: FloatParam,
    /// false = SMOOTH, true = RAZOR.
    #[id = "razor"]
    pub razor: BoolParam,
    #[id = "bypass"]
    pub bypass: BoolParam,
}

fn knob_0_10(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 10.0 })
        .with_smoother(SmoothingStyle::Linear(30.0))
        .with_value_to_string(formatters::v2s_f32_rounded(1))
}

impl Default for RazorbackParams {
    fn default() -> Self {
        Self {
            editor_state: nih_plug_egui::EguiState::from_size(editor::WIDTH, editor::HEIGHT),
            drive: knob_0_10("Drive", 5.0),
            tone: knob_0_10("Tone", 5.5),
            tight: knob_0_10("Tight", 4.0),
            level: FloatParam::new("Level", 0.0, FloatRange::Linear { min: -24.0, max: 12.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            razor: BoolParam::new("Razor", false).with_value_to_string(Arc::new(|v| {
                if v {
                    "Razor".into()
                } else {
                    "Smooth".into()
                }
            })),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
        }
    }
}

impl Default for Razorback {
    fn default() -> Self {
        Self {
            params: Arc::new(RazorbackParams::default()),
            sample_rate: 48000.0,
            channels: (0..MAX_CHANNELS).map(|_| ChannelState::new()).collect(),
            bypass_mix: Smoother::new(SmoothingStyle::Linear(10.0)),
            latency: 0,
            out_level: Arc::new(AtomicF32::new(0.0)),
            filter_countdown: 0,
        }
    }
}

/// Map 0..10 knob to a frequency on a log scale.
fn log_map(v: f32, lo: f32, hi: f32) -> f32 {
    lo * (hi / lo).powf((v / 10.0).clamp(0.0, 1.0))
}

impl Razorback {
    fn update_filters(&mut self, tone: f32, tight: f32) {
        let sr = self.sample_rate;
        let tight_hz = log_map(tight, 40.0, 900.0);
        let tone_hz = log_map(tone, 1200.0, 9500.0);
        for ch in self.channels.iter_mut() {
            ch.tight.set_highpass(tight_hz, 0.6, sr);
            ch.push.set_peaking(1100.0, 0.8, 6.0, sr);
            ch.tone.set_lowpass(tone_hz, 0.65, sr);
            ch.fizz.set_lowpass(7800.0, 0.6, sr);
        }
    }
}

impl Plugin for Razorback {
    const NAME: &'static str = "PowerG Razorback";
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
        editor::create(self.params.clone(), self.out_level.clone())
    }

    fn initialize(
        &mut self,
        _layout: &AudioIOLayout,
        config: &BufferConfig,
        context: &mut impl InitContext<Self>,
    ) -> bool {
        self.sample_rate = config.sample_rate;
        for ch in self.channels.iter_mut() {
            ch.dc.set_sample_rate(self.sample_rate);
        }
        self.latency = self.channels[0].os.latency() as usize;
        context.set_latency_samples(self.latency as u32);
        self.update_filters(self.params.tone.value(), self.params.tight.value());
        true
    }

    fn reset(&mut self) {
        self.channels.iter_mut().for_each(ChannelState::reset);
        self.bypass_mix.reset(if self.params.bypass.value() { 1.0 } else { 0.0 });
        self.filter_countdown = 0;
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        self.bypass_mix.set_target(self.sample_rate, if self.params.bypass.value() { 1.0 } else { 0.0 });
        let razor = self.params.razor.value();
        let mut peak = 0.0f32;

        for mut frame in buffer.iter_samples() {
            let drive = self.params.drive.smoothed.next();
            let tone = self.params.tone.smoothed.next();
            let tight = self.params.tight.smoothed.next();
            let level = rage_dsp::db_to_gain(self.params.level.smoothed.next());
            let mix = self.bypass_mix.next();

            // Recompute filter coefficients every 16 samples (cheap enough, smooth enough).
            if self.filter_countdown == 0 {
                self.update_filters(tone, tight);
                self.filter_countdown = 16;
            }
            self.filter_countdown -= 1;

            // Drive: +6 dB at 0 up to +46 dB at 10, on a dB (perceptually even) curve.
            let pre_gain = rage_dsp::db_to_gain(6.0 + drive * 4.0);
            // Keep loudness roughly even as drive rises.
            let makeup = 0.55;
            let latency = self.latency;

            for (ch_idx, sample) in frame.iter_mut().enumerate() {
                let Some(ch) = self.channels.get_mut(ch_idx) else { break };
                let dry_in = *sample;

                // Delay the dry signal by the oversampler latency so bypass fades are click- and
                // comb-free.
                ch.dry[ch.dry_pos] = dry_in;
                let dry = ch.dry[(ch.dry_pos + DRY_DELAY_MAX - latency) % DRY_DELAY_MAX];
                ch.dry_pos = (ch.dry_pos + 1) % DRY_DELAY_MAX;

                if mix >= 1.0 {
                    *sample = dry;
                    continue;
                }

                let x = ch.push.process(ch.tight.process(dry_in)) * pre_gain;
                let clipped = ch.os.process(x, |v| {
                    if razor {
                        shaper::rounded_hard_clip(v * 1.4 + 0.08, 0.22) - shaper::rounded_hard_clip(0.08, 0.22)
                    } else {
                        shaper::diode_asym(v)
                    }
                });
                let y = ch.fizz.process(ch.tone.process(ch.dc.process(clipped))) * makeup * level;
                peak = peak.max(y.abs());
                *sample = y * (1.0 - mix) + dry * mix;
            }
        }

        // Peak-hold with decay for the UI.
        let prev = self.out_level.load(std::sync::atomic::Ordering::Relaxed);
        self.out_level.store(peak.max(prev * 0.85), std::sync::atomic::Ordering::Relaxed);
        ProcessStatus::Normal
    }
}

impl ClapPlugin for Razorback {
    const CLAP_ID: &'static str = "com.powerg-rage.razorback";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Tight, aggressive overdrive for metal rhythm");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Distortion, ClapFeature::Mono, ClapFeature::Stereo];
}

impl Vst3Plugin for Razorback {
    const VST3_CLASS_ID: [u8; 16] = *b"PGRageRazorback1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Distortion];
}

nih_export_clap!(Razorback);
nih_export_vst3!(Razorback);

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48000.0;

    fn plugin() -> Razorback {
        let p = Razorback::default();
        for f in [&p.params.drive, &p.params.tone, &p.params.tight, &p.params.level] {
            rage_test::reset_smoother(f, SR);
        }
        p
    }

    #[test]
    fn processes_a_riff_cleanly_in_mono_and_stereo() {
        let input = rage_test::guitar::chug_riff(SR);
        for channels in [1, 2] {
            let out = rage_test::render(&mut plugin(), &input, channels, SR);
            rage_test::assert_sane(&out);
            let level = rage_test::rms(&out[0]);
            assert!(level > 0.02, "too quiet: rms {level}");
        }
    }

    #[test]
    fn silence_in_silence_out() {
        let out = rage_test::render(&mut plugin(), &vec![0.0; 48000], 1, SR);
        assert!(rage_test::peak(&out[0]) < 1e-6);
    }

    /// `RAGE_DEMO=1 cargo test -p razorback demo -- --nocapture` writes target/demo/razorback.wav
    #[test]
    fn demo() {
        if std::env::var("RAGE_DEMO").is_err() {
            return;
        }
        let input = rage_test::guitar::chug_riff(SR);
        let out = rage_test::render(&mut plugin(), &input, 1, SR);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/demo");
        rage_test::write_wav(&dir.join("di_riff.wav"), &[input], SR);
        rage_test::write_wav(&dir.join("razorback.wav"), &out, SR);
    }
}
