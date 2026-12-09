//! # PowerG Ragehead
//!
//! An original three-stage high-gain amp head with a cab IR loader. Mono in, mono or stereo out.
//!
//! ```text
//! in ─┬─> tight HP ─> bite shelf ─> GAIN ─> [4x oversampled: V1 ─> V2 ─> (V3 in RAGE mode)]
//!     │                                       ─> DC block ─> BASS/MIDDLE/TREBLE stack
//!     │                                       ─> DEPTH + PRESENCE ─> MASTER ─> [2x power amp]
//!     └─> gate detector ─────────────────────> NOISE GATE ─> CAB (IR convolution) ─> OUTPUT
//! ```
//!
//! Inspired by the general idea of modern high-gain amps, but not a model of any real product.

use nih_plug::prelude::*;
use parking_lot::RwLock;
use rage_dsp::cab::{self, CabEngine, CabLoader};
use rage_dsp::{shaper, Biquad, DcBlocker, NoiseGate, OnePole, Oversampler};
use std::sync::atomic::Ordering;
use std::sync::Arc;

mod editor;

const CAB_DELAY: usize = rage_dsp::Convolver::BLOCK;

/// Values the audio thread publishes for the UI (meters, LEDs).
#[derive(Default)]
pub struct Meters {
    pub input: AtomicF32,
    pub output: AtomicF32,
    pub gate: AtomicF32,
}

pub struct Ragehead {
    params: Arc<RageheadParams>,
    sample_rate: f32,
    input_channels: usize,

    // Preamp
    tight: Biquad,
    bite: Biquad,
    pre_os: Oversampler,
    v1_lp: OnePole,
    v2_lp: OnePole,
    v3_lp: OnePole,
    dc: DcBlocker,
    // Tone stack and power section
    bass: Biquad,
    mid: Biquad,
    treble: Biquad,
    depth: Biquad,
    presence: Biquad,
    power_os: Oversampler,
    power_dc: DcBlocker,
    gate: NoiseGate,
    // Cab
    cab: CabEngine,
    cab_loader: Arc<CabLoader>,
    cab_bypass_delay: [f32; CAB_DELAY],
    cab_bypass_pos: usize,

    meters: Arc<Meters>,
    filter_countdown: u32,
}

#[derive(Params)]
pub struct RageheadParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<nih_plug_egui::EguiState>,
    /// Full path of the loaded IR WAV ("" = built-in cab). Saved with the DAW project.
    #[persist = "ir-path"]
    pub ir_path: Arc<RwLock<String>>,

    #[id = "gate"]
    pub gate: FloatParam,
    #[id = "gain"]
    pub gain: FloatParam,
    #[id = "bass"]
    pub bass: FloatParam,
    #[id = "mid"]
    pub mid: FloatParam,
    #[id = "treble"]
    pub treble: FloatParam,
    #[id = "presence"]
    pub presence: FloatParam,
    #[id = "depth"]
    pub depth: FloatParam,
    #[id = "master"]
    pub master: FloatParam,
    /// false = CRUNCH (two stages), true = RAGE (three stages).
    #[id = "rage"]
    pub rage: BoolParam,
    #[id = "cab"]
    pub cab: BoolParam,
    #[id = "output"]
    pub output: FloatParam,
}

fn knob_0_10(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 10.0 })
        .with_smoother(SmoothingStyle::Linear(40.0))
        .with_value_to_string(formatters::v2s_f32_rounded(1))
}

fn channel_param(default_rage: bool) -> BoolParam {
    BoolParam::new("Channel", default_rage).with_value_to_string(Arc::new(|v| {
        if v {
            "Rage".into()
        } else {
            "Crunch".into()
        }
    }))
}

impl Default for RageheadParams {
    fn default() -> Self {
        Self {
            editor_state: nih_plug_egui::EguiState::from_size(editor::WIDTH, editor::HEIGHT),
            ir_path: Arc::new(RwLock::new(String::new())),
            gate: FloatParam::new("Gate", -66.0, FloatRange::Linear { min: -96.0, max: -30.0 })
                .with_unit(" dB")
                .with_value_to_string(Arc::new(|v| if v <= -96.0 { "Off".into() } else { format!("{v:.0}") })),
            gain: knob_0_10("Gain", 6.5),
            bass: knob_0_10("Bass", 5.5),
            mid: knob_0_10("Middle", 4.5),
            treble: knob_0_10("Treble", 6.0),
            presence: knob_0_10("Presence", 5.5),
            depth: knob_0_10("Depth", 5.0),
            master: knob_0_10("Master", 5.0),
            rage: channel_param(true),
            cab: BoolParam::new("Cab", true),
            output: FloatParam::new("Output", 0.0, FloatRange::Linear { min: -24.0, max: 12.0 })
                .with_smoother(SmoothingStyle::Linear(40.0))
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
        }
    }
}

impl Default for Ragehead {
    fn default() -> Self {
        let (cab, cab_loader) = cab::new(48000.0);
        Self {
            params: Arc::new(RageheadParams::default()),
            sample_rate: 48000.0,
            input_channels: 1,
            tight: Biquad::default(),
            bite: Biquad::default(),
            pre_os: Oversampler::new(4, 16),
            v1_lp: OnePole::default(),
            v2_lp: OnePole::default(),
            v3_lp: OnePole::default(),
            dc: DcBlocker::default(),
            bass: Biquad::default(),
            mid: Biquad::default(),
            treble: Biquad::default(),
            depth: Biquad::default(),
            presence: Biquad::default(),
            power_os: Oversampler::new(2, 16),
            power_dc: DcBlocker::default(),
            gate: NoiseGate::new(48000.0),
            cab,
            cab_loader,
            cab_bypass_delay: [0.0; CAB_DELAY],
            cab_bypass_pos: 0,
            meters: Arc::new(Meters::default()),
            filter_countdown: 0,
        }
    }
}

/// Knob 0..10 to a symmetric boost/cut in dB.
fn knob_db(v: f32, range: f32) -> f32 {
    (v / 5.0 - 1.0) * range
}

impl Ragehead {
    fn update_filters(&mut self, bass: f32, mid: f32, treble: f32, presence: f32, depth: f32) {
        let sr = self.sample_rate;
        self.bass.set_low_shelf(110.0, 0.7, knob_db(bass, 10.0), sr);
        // A touch of built-in scoop: the middle knob at noon is -2 dB.
        self.mid.set_peaking(720.0, 0.65, knob_db(mid, 10.0) - 2.0, sr);
        self.treble.set_high_shelf(2600.0, 0.7, knob_db(treble, 10.0), sr);
        self.depth.set_peaking(88.0, 1.1, depth * 1.0, sr);
        self.presence.set_high_shelf(3800.0, 0.7, presence * 0.9, sr);
    }

    fn latency(&self) -> u32 {
        self.pre_os.latency() + self.power_os.latency() + self.cab.latency()
    }
}

impl Plugin for Ragehead {
    const NAME: &'static str = "PowerG Ragehead";
    const VENDOR: &'static str = "PowerG RAGE";
    const URL: &'static str = "https://github.com/GurskyG/PowerG_RAGE";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // Guitar is mono; offer mono->stereo so the amp can sit on a stereo track.
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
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
        editor::create(self.params.clone(), self.meters.clone(), self.cab_loader.clone())
    }

    fn initialize(
        &mut self,
        layout: &AudioIOLayout,
        config: &BufferConfig,
        context: &mut impl InitContext<Self>,
    ) -> bool {
        self.sample_rate = config.sample_rate;
        self.input_channels = layout.main_input_channels.map_or(1, |c| c.get() as usize);
        let sr = self.sample_rate;

        self.tight.set_highpass(120.0, 0.6, sr);
        self.bite.set_high_shelf(2800.0, 0.7, 3.0, sr);
        // One-poles inside the 4x oversampler run at 4x the rate.
        self.v1_lp.set_cutoff(11000.0, sr * 4.0);
        self.v2_lp.set_cutoff(7500.0, sr * 4.0);
        self.v3_lp.set_cutoff(6500.0, sr * 4.0);
        self.dc.set_sample_rate(sr);
        self.power_dc.set_sample_rate(sr);
        self.gate.set_sample_rate(sr);

        // Restore the IR saved with the project (or the built-in cab) at this sample rate.
        self.cab_loader.set_path(&self.params.ir_path.read());
        self.cab.rebuild(&self.cab_loader, sr);

        let p = &self.params;
        let (b, m, t, pr, d) = (p.bass.value(), p.mid.value(), p.treble.value(), p.presence.value(), p.depth.value());
        self.update_filters(b, m, t, pr, d);
        context.set_latency_samples(self.latency());
        true
    }

    fn reset(&mut self) {
        for f in [
            &mut self.tight,
            &mut self.bite,
            &mut self.bass,
            &mut self.mid,
            &mut self.treble,
            &mut self.depth,
            &mut self.presence,
        ] {
            f.reset();
        }
        self.pre_os.reset();
        self.power_os.reset();
        self.v1_lp.reset();
        self.v2_lp.reset();
        self.v3_lp.reset();
        self.dc.reset();
        self.power_dc.reset();
        self.gate.reset();
        self.cab.reset();
        self.cab_bypass_delay = [0.0; CAB_DELAY];
        self.filter_countdown = 0;
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        self.cab.poll();
        let rage = self.params.rage.value();
        let cab_on = self.params.cab.value();
        self.gate.set_threshold_db(self.params.gate.value());
        let stereo_in = self.input_channels >= 2;

        let mut in_peak = 0.0f32;
        let mut out_peak = 0.0f32;

        for mut frame in buffer.iter_samples() {
            let p = &self.params;
            let gain = p.gain.smoothed.next();
            let (bass, mid, treble) = (p.bass.smoothed.next(), p.mid.smoothed.next(), p.treble.smoothed.next());
            let (presence, depth) = (p.presence.smoothed.next(), p.depth.smoothed.next());
            let master = p.master.smoothed.next();
            let output = rage_dsp::db_to_gain(p.output.smoothed.next());

            if self.filter_countdown == 0 {
                self.update_filters(bass, mid, treble, presence, depth);
                self.filter_countdown = 16;
            }
            self.filter_countdown -= 1;

            // Mono guitar in: use the left input, or the average of a stereo input.
            let left = frame.get_mut(0).map_or(0.0, |s| *s);
            let x = if stereo_in { 0.5 * (left + frame.get_mut(1).map_or(left, |s| *s)) } else { left };
            in_peak = in_peak.max(x.abs());

            // ---- Preamp ----
            let drive = rage_dsp::db_to_gain(gain * 3.6); // 0..+36 dB
            let pre = self.bite.process(self.tight.process(x)) * drive;
            let (v1, v2, v3) = (&mut self.v1_lp, &mut self.v2_lp, &mut self.v3_lp);
            let shaped = self.pre_os.process(pre, |s| {
                let a = v1.lowpass(shaper::triode(s * 6.0, 0.22));
                let b = v2.lowpass(shaper::triode(a * 5.0, 0.15));
                if rage {
                    v3.lowpass(shaper::triode(b * 4.0, 0.3)) * 0.9
                } else {
                    b
                }
            });
            let pre_out = self.dc.process(shaped);

            // ---- Tone stack ----
            let toned = self.treble.process(self.mid.process(self.bass.process(pre_out)));

            // ---- Power amp ----
            let master_gain = rage_dsp::db_to_gain(-24.0 + master * 3.6); // -24..+12 dB into the power stage
            let fed = self.presence.process(self.depth.process(toned)) * master_gain;
            let powered = self.power_dc.process(self.power_os.process(fed, |s| shaper::soft_clip(s * 1.2) * 0.85));

            // ---- Gate (keyed from the clean input) ----
            let gated = self.gate.process(x, powered);

            // ---- Cab ----
            // Always run the convolver so latency stays constant; bypass uses a matching delay.
            let cabbed = self.cab.process(gated);
            let delayed = self.cab_bypass_delay[self.cab_bypass_pos];
            self.cab_bypass_delay[self.cab_bypass_pos] = gated;
            self.cab_bypass_pos = (self.cab_bypass_pos + 1) % CAB_DELAY;
            let y = if cab_on { cabbed * 0.2 } else { delayed * 0.35 } * output;

            out_peak = out_peak.max(y.abs());
            for s in frame.iter_mut() {
                *s = y;
            }
        }

        let m = &self.meters;
        let decay = |a: &AtomicF32, v: f32| a.store(v.max(a.load(Ordering::Relaxed) * 0.9), Ordering::Relaxed);
        decay(&m.input, in_peak);
        decay(&m.output, out_peak);
        m.gate.store(self.gate.gain(), Ordering::Relaxed);
        ProcessStatus::Normal
    }
}

impl ClapPlugin for Ragehead {
    const CLAP_ID: &'static str = "com.powerg-rage.ragehead";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Three-stage high-gain amp head with IR cab loader");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Distortion, ClapFeature::Mono, ClapFeature::Stereo];
}

impl Vst3Plugin for Ragehead {
    const VST3_CLASS_ID: [u8; 16] = *b"PGRageRageHead01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Distortion, Vst3SubCategory::Mono];
}

nih_export_clap!(Ragehead);
nih_export_vst3!(Ragehead);

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48000.0;

    fn plugin(rage: bool) -> Ragehead {
        let params = RageheadParams { rage: channel_param(rage), ..Default::default() };
        let p = Ragehead { params: Arc::new(params), ..Default::default() };
        let ps = &p.params;
        for f in [&ps.gain, &ps.bass, &ps.mid, &ps.treble, &ps.presence, &ps.depth, &ps.master, &ps.output] {
            rage_test::reset_smoother(f, SR);
        }
        p
    }

    #[test]
    fn processes_a_riff_cleanly_on_all_layouts() {
        let input = rage_test::guitar::chug_riff(SR);
        for channels in [1, 2] {
            let out = rage_test::render(&mut plugin(true), &input, channels, SR);
            rage_test::assert_sane(&out);
            let level = rage_test::rms(&out[0]);
            assert!(level > 0.02, "too quiet: rms {level}");
            if channels == 2 {
                assert_eq!(out[0], out[1], "mono amp should feed both outputs equally");
            }
        }
    }

    #[test]
    fn gate_silences_noise_floor() {
        // -80 dBFS hiss should be gated with the default gate setting.
        let mut s = 1u32;
        let hiss: Vec<f32> = (0..48000)
            .map(|_| {
                s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                ((s >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 2e-4
            })
            .collect();
        let out = rage_test::render(&mut plugin(true), &hiss, 1, SR);
        let tail = &out[0][24000..];
        assert!(rage_test::peak(tail) < 1e-3, "gate leaked: {}", rage_test::peak(tail));
    }

    /// `RAGE_DEMO=1 cargo test -p ragehead demo -- --nocapture` writes demo WAVs to target/demo/
    #[test]
    fn demo() {
        if std::env::var("RAGE_DEMO").is_err() {
            return;
        }
        let input = rage_test::guitar::chug_riff(SR);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/demo");
        let out = rage_test::render(&mut plugin(true), &input, 1, SR);
        rage_test::write_wav(&dir.join("ragehead_rage.wav"), &out, SR);
        let out = rage_test::render(&mut plugin(false), &input, 1, SR);
        rage_test::write_wav(&dir.join("ragehead_crunch.wav"), &out, SR);
    }
}
