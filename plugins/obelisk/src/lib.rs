//! # PowerG Obelisk
//!
//! A one-knob modern high-gain amp. One big GAIN knob turns a whole voiced rig: a fixed mid-hump
//! boost pedal into a four-stage cascaded preamp, a scooped tone stack, a push-pull power amp and
//! a tight closed-back 4x12. The knob sets the preamp gain and, with it, how deep the mid scoop
//! goes and how much the output is trimmed, so every position is a usable, level-matched tone.
//! The scratch on the scale marks the rhythm sweet spot (6.5).
//!
//! ```text
//! in ─┬─> [4x oversampled: BOOST (720 Hz mid-hump diode clip) ─> V1 ─> GAIN ─> V2 ─> V3 (cold) ─> V4]
//!     │      ─> DC block ─> scooped tone stack ─> resonance + presence ─> [2x push-pull power amp]
//!     ├─> gate detector ─────────────────────> NOISE GATE ─> CAB (tight 4x12 IR) ─> OUTPUT
//!     └─> tuner tap (clean input, read by the editor)
//! ```
//!
//! Tightness comes from cutting lows *before* the distortion (boost hump and interstage high-passes)
//! and putting the thump back *after* it (power-amp resonance and the cab), so palm mutes stay
//! punchy instead of smearing. Each stage gets a Miller-style low-pass and the cab rolls off
//! steeply above 5 kHz so the gain stays smooth, not fizzy.
//!
//! An original design in the spirit of one-knob studio amp plugins, not a model of any product.

use nih_plug::prelude::*;
use parking_lot::RwLock;
use rage_dsp::cab::{self, CabEngine, CabLoader};
use rage_dsp::{shaper, Biquad, DcBlocker, NoiseGate, OnePole, Oversampler, SampleTap};
use std::sync::atomic::Ordering;
use std::sync::Arc;

mod editor;

const CAB_DELAY: usize = rage_dsp::Convolver::BLOCK;
const OS: f32 = 4.0;
/// Where the scratch on the scale sits, and the default.
pub const SWEET_SPOT: f32 = 6.5;

/// Values the audio thread publishes for the UI (meters, LEDs, tuner).
pub struct Meters {
    pub input: AtomicF32,
    pub output: AtomicF32,
    pub gate: AtomicF32,
    pub sample_rate: AtomicF32,
    /// Clean input for the tuner.
    pub tap: SampleTap,
}

impl Default for Meters {
    fn default() -> Self {
        Self {
            input: AtomicF32::new(0.0),
            output: AtomicF32::new(0.0),
            gate: AtomicF32::new(0.0),
            sample_rate: AtomicF32::new(48000.0),
            tap: SampleTap::new(rage_ui::tuner::TAP_LEN),
        }
    }
}

/// The oversampled preamp: boost pedal plus four triode stages. Filters run at 4x the rate.
#[derive(Default)]
struct Preamp {
    boost_hp: OnePole,
    boost_fb: OnePole,
    boost_tone: OnePole,
    v1_lp: OnePole,
    c1_hp: OnePole,
    v2_lp: OnePole,
    c2_hp: OnePole,
    v3_lp: OnePole,
    v4_lp: OnePole,
}

impl Preamp {
    fn set_sample_rate(&mut self, sr: f32) {
        let fs = sr * OS;
        self.boost_hp.set_cutoff(720.0, fs); // the classic mid-hump: lows pass clean, mids get pushed
        self.boost_fb.set_cutoff(5600.0, fs);
        self.boost_tone.set_cutoff(4200.0, fs);
        self.v1_lp.set_cutoff(13000.0, fs);
        self.c1_hp.set_cutoff(110.0, fs); // small coupling cap: keeps chugs tight
        self.v2_lp.set_cutoff(9500.0, fs);
        self.c2_hp.set_cutoff(60.0, fs);
        self.v3_lp.set_cutoff(7500.0, fs);
        self.v4_lp.set_cutoff(6500.0, fs);
    }

    fn reset(&mut self) {
        for f in [
            &mut self.boost_hp,
            &mut self.boost_fb,
            &mut self.boost_tone,
            &mut self.v1_lp,
            &mut self.c1_hp,
            &mut self.v2_lp,
            &mut self.c2_hp,
            &mut self.v3_lp,
            &mut self.v4_lp,
        ] {
            f.reset();
        }
    }

    /// One sample at the oversampled rate. `gain` is the linear gain-pot value between V1 and V2.
    #[inline]
    fn tick(&mut self, s: f32, gain: f32) -> f32 {
        // Boost pedal: low drive, high level. Only the band above ~720 Hz goes through the diode
        // clipper; the clean low end is added back underneath, as in a classic mid-hump overdrive.
        let mids = self.boost_fb.lowpass(self.boost_hp.highpass(s) * 4.0);
        let clipped = 0.5 * shaper::diode_asym(mids * 2.0);
        let boosted = self.boost_tone.lowpass(s + clipped);

        let v1 = self.v1_lp.lowpass(shaper::triode(boosted * 1.3, 0.12));
        let v2_in = self.c1_hp.highpass(v1) * gain;
        let v2 = self.v2_lp.lowpass(shaper::triode(v2_in * 5.0, 0.2));
        let v3_in = self.c2_hp.highpass(v2);
        // Cold-biased clipper: asymmetric, the main source of the saturated "chunk".
        let v3 = self.v3_lp.lowpass(shaper::triode(v3_in * 1.6, 0.42));
        self.v4_lp.lowpass(shaper::triode(v3 * 0.9, 0.08))
    }
}

pub struct Obelisk {
    params: Arc<ObeliskParams>,
    sample_rate: f32,
    input_channels: usize,

    input_dc: DcBlocker,
    pre_os: Oversampler,
    pre: Preamp,
    dc: DcBlocker,
    // Tone stack and power section
    low: Biquad,
    scoop: Biquad,
    smooth: Biquad,
    high: Biquad,
    resonance: Biquad,
    presence: Biquad,
    body: Biquad,
    honk: Biquad,
    power_os: Oversampler,
    power_dc: DcBlocker,
    sag: f32,
    sag_coef: f32,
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
pub struct ObeliskParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<nih_plug_egui::EguiState>,
    /// Full path of the loaded IR WAV ("" = built-in cab). Saved with the DAW project.
    #[persist = "ir-path"]
    pub ir_path: Arc<RwLock<String>>,

    /// The one knob.
    #[id = "gain"]
    pub gain: FloatParam,
    #[id = "gate"]
    pub gate: FloatParam,
    #[id = "cab"]
    pub cab: BoolParam,
    #[id = "output"]
    pub output: FloatParam,
}

impl Default for ObeliskParams {
    fn default() -> Self {
        Self {
            editor_state: nih_plug_egui::EguiState::from_size(editor::WIDTH, editor::HEIGHT),
            ir_path: Arc::new(RwLock::new(String::new())),
            gain: FloatParam::new("Gain", SWEET_SPOT, FloatRange::Linear { min: 0.0, max: 10.0 })
                .with_smoother(SmoothingStyle::Linear(40.0))
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            gate: FloatParam::new("Gate", -68.0, FloatRange::Linear { min: -96.0, max: -30.0 })
                .with_unit(" dB")
                .with_value_to_string(Arc::new(|v| if v <= -96.0 { "Off".into() } else { format!("{v:.0}") })),
            cab: BoolParam::new("Cab", true),
            output: FloatParam::new("Output", 0.0, FloatRange::Linear { min: -24.0, max: 12.0 })
                .with_smoother(SmoothingStyle::Linear(40.0))
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
        }
    }
}

impl Default for Obelisk {
    fn default() -> Self {
        let (cab, cab_loader) =
            cab::new_with_default(48000.0, rage_dsp::ir::default_cab_tight_4x12, "Built-in Tight 4x12");
        Self {
            params: Arc::new(ObeliskParams::default()),
            sample_rate: 48000.0,
            input_channels: 1,
            input_dc: DcBlocker::default(),
            pre_os: Oversampler::new(4, 16),
            pre: Preamp::default(),
            dc: DcBlocker::default(),
            low: Biquad::default(),
            scoop: Biquad::default(),
            smooth: Biquad::default(),
            high: Biquad::default(),
            resonance: Biquad::default(),
            presence: Biquad::default(),
            body: Biquad::default(),
            honk: Biquad::default(),
            power_os: Oversampler::new(2, 16),
            power_dc: DcBlocker::default(),
            sag: 0.0,
            sag_coef: 0.0,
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

/// What the one knob does at position `k` (0..10): (gain-pot gain, scoop dB, output trim gain).
pub(crate) fn macro_map(k: f32) -> (f32, f32, f32) {
    let t = (k / 10.0).clamp(0.0, 1.0);
    let gain = rage_dsp::db_to_gain(-22.0 + 36.0 * t.powf(0.8));
    let scoop = -2.5 - 3.5 * t;
    let trim = rage_dsp::db_to_gain(8.0 * (1.0 - t).powi(3) - 4.0 * t);
    (gain, scoop, trim)
}

impl Obelisk {
    fn update_filters(&mut self, knob: f32) {
        let sr = self.sample_rate;
        let (_, scoop, _) = macro_map(knob);
        self.scoop.set_peaking(620.0, 0.75, scoop, sr);
    }

    fn latency(&self) -> u32 {
        self.pre_os.latency() + self.power_os.latency() + self.cab.latency()
    }
}

impl Plugin for Obelisk {
    const NAME: &'static str = "PowerG Obelisk";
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
        self.meters.sample_rate.store(sr, Ordering::Relaxed);

        self.input_dc.set_sample_rate(sr);
        self.pre.set_sample_rate(sr);
        self.dc.set_sample_rate(sr);
        self.power_dc.set_sample_rate(sr);
        self.gate.set_sample_rate(sr);

        // Fixed voicing around the knob-driven scoop.
        self.low.set_low_shelf(140.0, 0.7, -1.5, sr);
        self.smooth.set_peaking(3300.0, 1.4, -2.5, sr); // takes the edge off the pick attack
        self.high.set_high_shelf(2000.0, 0.7, 1.5, sr);
        self.resonance.set_peaking(90.0, 1.0, 5.0, sr); // the thump comes back after the gain
        self.presence.set_high_shelf(3800.0, 0.7, 1.0, sr);
        // Speaker-load voicing after the power amp: the low-end weight of a closed 4x12 pushing
        // air, and less of the boost pedal's 1.3 kHz honk.
        self.body.set_low_shelf(150.0, 0.7, 6.0, sr);
        self.honk.set_peaking(1300.0, 0.9, -4.0, sr);
        // Silicon-rectifier sag: fast and shallow.
        self.sag_coef = 1.0 - (-1.0 / (0.03 * sr)).exp();

        self.cab_loader.set_path(&self.params.ir_path.read());
        self.cab.rebuild(&self.cab_loader, sr);

        self.update_filters(self.params.gain.value());
        context.set_latency_samples(self.latency());
        true
    }

    fn reset(&mut self) {
        for f in [
            &mut self.low,
            &mut self.scoop,
            &mut self.smooth,
            &mut self.high,
            &mut self.resonance,
            &mut self.presence,
            &mut self.body,
            &mut self.honk,
        ] {
            f.reset();
        }
        self.input_dc.reset();
        self.pre_os.reset();
        self.pre.reset();
        self.power_os.reset();
        self.dc.reset();
        self.power_dc.reset();
        self.sag = 0.0;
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
        let cab_on = self.params.cab.value();
        self.gate.set_threshold_db(self.params.gate.value());
        let stereo_in = self.input_channels >= 2;

        let mut in_peak = 0.0f32;
        let mut out_peak = 0.0f32;

        for mut frame in buffer.iter_samples() {
            let knob = self.params.gain.smoothed.next();
            let output = rage_dsp::db_to_gain(self.params.output.smoothed.next());
            if self.filter_countdown == 0 {
                self.update_filters(knob);
                self.filter_countdown = 16;
            }
            self.filter_countdown -= 1;
            let (gain, _, trim) = macro_map(knob);

            let left = frame.get_mut(0).map_or(0.0, |s| *s);
            let x = if stereo_in { 0.5 * (left + frame.get_mut(1).map_or(left, |s| *s)) } else { left };
            in_peak = in_peak.max(x.abs());
            self.meters.tap.push(x);

            // ---- Boost + preamp ----
            let pre = &mut self.pre;
            let shaped = self.pre_os.process(self.input_dc.process(x), |s| pre.tick(s, gain));
            let pre_out = self.dc.process(shaped);

            // ---- Tone stack ----
            let toned = self.high.process(self.smooth.process(self.scoop.process(self.low.process(pre_out))));

            // ---- Power amp ----
            let fed = self.presence.process(self.resonance.process(toned)) * 0.5;
            let drive = 1.0 / (1.0 + 0.25 * self.sag);
            let powered = self.power_os.process(fed * drive, |s| shaper::soft_clip(s * 1.1) * 0.9);
            self.sag += (powered.abs() - self.sag) * self.sag_coef;
            let powered = self.honk.process(self.body.process(self.power_dc.process(powered))) * trim;

            // ---- Gate (keyed from the clean input) ----
            let gated = self.gate.process(x, powered);

            // ---- Cab ----
            let cabbed = self.cab.process(gated);
            let delayed = self.cab_bypass_delay[self.cab_bypass_pos];
            self.cab_bypass_delay[self.cab_bypass_pos] = gated;
            self.cab_bypass_pos = (self.cab_bypass_pos + 1) % CAB_DELAY;
            let y = if cab_on { cabbed * 0.55 } else { delayed * 0.8 } * output;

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

impl ClapPlugin for Obelisk {
    const CLAP_ID: &'static str = "com.powerg-rage.obelisk";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("One-knob modern high-gain amp with built-in boost, tight 4x12, IR loader and tuner");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Distortion, ClapFeature::Mono, ClapFeature::Stereo];
}

impl Vst3Plugin for Obelisk {
    const VST3_CLASS_ID: [u8; 16] = *b"PGRageObelisk001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Distortion, Vst3SubCategory::Mono];
}

nih_export_clap!(Obelisk);
nih_export_vst3!(Obelisk);

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48000.0;

    fn plugin(knob: f32) -> Obelisk {
        let mut params = ObeliskParams::default();
        params.gain = FloatParam::new("Gain", knob, FloatRange::Linear { min: 0.0, max: 10.0 })
            .with_smoother(SmoothingStyle::Linear(40.0));
        let p = Obelisk { params: Arc::new(params), ..Default::default() };
        for f in [&p.params.gain, &p.params.output] {
            rage_test::reset_smoother(f, SR);
        }
        p
    }

    #[test]
    fn gain_staging_across_the_knob() {
        let input = rage_test::guitar::chug_riff(SR);
        for knob in [0.0, 3.0, SWEET_SPOT, 10.0] {
            for channels in [1, 2] {
                let out = rage_test::render(&mut plugin(knob), &input, channels, SR);
                rage_test::assert_sane(&out);
                let (pk, level) = (rage_test::peak(&out[0]), rage_test::rms(&out[0]));
                assert!(level > 0.02, "knob {knob}: too quiet, rms {level}");
                assert!(pk < 0.8, "knob {knob}: too hot, peak {pk}");
                if channels == 2 {
                    assert_eq!(out[0], out[1], "mono amp should feed both outputs equally");
                }
            }
        }
    }

    #[test]
    fn knob_is_roughly_level_matched() {
        let input = rage_test::guitar::chug_riff(SR);
        let lo = rage_test::rms(&rage_test::render(&mut plugin(2.0), &input, 1, SR)[0]);
        let hi = rage_test::rms(&rage_test::render(&mut plugin(10.0), &input, 1, SR)[0]);
        let db = 20.0 * (hi / lo).log10();
        assert!(db.abs() < 6.0, "level jumps {db:.1} dB across the knob");
    }

    #[test]
    fn gate_silences_noise_floor() {
        let mut s = 1u32;
        let hiss: Vec<f32> = (0..48000)
            .map(|_| {
                s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                ((s >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 2e-4
            })
            .collect();
        let out = rage_test::render(&mut plugin(10.0), &hiss, 1, SR);
        let tail = &out[0][24000..];
        assert!(rage_test::peak(tail) < 1e-3, "gate leaked: {}", rage_test::peak(tail));
    }

    /// `RAGE_DEMO=1 cargo test -p obelisk demo -- --nocapture` writes demo WAVs to target/demo/
    #[test]
    fn demo() {
        if std::env::var("RAGE_DEMO").is_err() {
            return;
        }
        let input = rage_test::guitar::chug_riff(SR);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/demo");
        for (name, knob) in
            [("obelisk_0", 0.0), ("obelisk_3", 3.0), ("obelisk_sweet_spot", SWEET_SPOT), ("obelisk_10", 10.0)]
        {
            let out = rage_test::render(&mut plugin(knob), &input, 1, SR);
            rage_test::write_wav(&dir.join(format!("{name}.wav")), &out, SR);
        }
    }
}
