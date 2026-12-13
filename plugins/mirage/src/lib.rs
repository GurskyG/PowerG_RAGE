//! # PowerG Mirage
//!
//! A premium stereo delay with a phaser built into its repeats. Clean, hi-fi echoes that can
//! bounce between the speakers (ping-pong), a gentle modulation for depth, and a six-stage phaser
//! that sweeps the echoes so they shimmer like heat haze while your dry signal stays untouched.
//!
//! ```text
//!          ┌──────────────────────────────────────────────────────────> dry ─────────┐
//! in L/R ──┤                                                                          (+) ─> out L/R
//!          └> (+) ─> delay L ─┬─> LOW CUT ─> TONE ─┬─> PHASER (stereo LFO) ─> MIX ──┘
//!              ^   delay R ─┤                    │
//!              └── FEEDBACK ┴── (ping-pong: L feeds R, R feeds L) <──┘
//! ```
//!
//! Bypass lets the repeats ring out (trails).

use nih_plug::prelude::*;
use rage_dsp::{shaper, DelayLine, Lfo, OnePole, Phaser};
use std::sync::atomic::Ordering;
use std::sync::Arc;

mod editor;

pub const MAX_TIME_MS: f32 = 2000.0;

/// Values the audio thread publishes for the UI.
#[derive(Default)]
pub struct Meters {
    pub wet_l: AtomicF32,
    pub wet_r: AtomicF32,
    /// Current phaser sweep 0..1 (for the display).
    pub sweep: AtomicF32,
}

pub struct Mirage {
    params: Arc<MirageParams>,
    sample_rate: f32,
    input_channels: usize,
    lines: [DelayLine; 2],
    tone: [OnePole; 2],
    low_cut: [OnePole; 2],
    phasers: [Phaser; 2],
    phase_lfo: [Lfo; 2],
    mod_lfo: [Lfo; 2],
    send: Smoother<f32>,
    phase_amt: Smoother<f32>,
    time_samples: f32,
    glide: f32,
    meters: Arc<Meters>,
}

#[derive(Params)]
pub struct MirageParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<nih_plug_egui::EguiState>,

    #[id = "time"]
    pub time: FloatParam,
    #[id = "feedback"]
    pub feedback: FloatParam,
    #[id = "tone"]
    pub tone: FloatParam,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "mod"]
    pub modulation: FloatParam,
    #[id = "pingpong"]
    pub ping_pong: BoolParam,

    #[id = "phase_on"]
    pub phase_on: BoolParam,
    #[id = "phase_rate"]
    pub phase_rate: FloatParam,
    #[id = "phase_depth"]
    pub phase_depth: FloatParam,
    #[id = "phase_res"]
    pub phase_res: FloatParam,

    #[id = "bypass"]
    pub bypass: BoolParam,
}

fn knob_0_10(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 10.0 })
        .with_smoother(SmoothingStyle::Linear(30.0))
        .with_value_to_string(formatters::v2s_f32_rounded(1))
}

fn on_off(name: &str, default: bool) -> BoolParam {
    BoolParam::new(name, default).with_value_to_string(Arc::new(|v| if v { "On".into() } else { "Off".into() }))
}

impl Default for MirageParams {
    fn default() -> Self {
        Self {
            editor_state: nih_plug_egui::EguiState::from_size(editor::WIDTH, editor::HEIGHT),
            time: FloatParam::new(
                "Time",
                420.0,
                FloatRange::Skewed { min: 20.0, max: MAX_TIME_MS, factor: FloatRange::skew_factor(-1.4) },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
            feedback: knob_0_10("Feedback", 4.5),
            tone: knob_0_10("Tone", 6.0),
            mix: knob_0_10("Mix", 3.5),
            modulation: knob_0_10("Mod", 2.0),
            ping_pong: on_off("Ping-Pong", true),
            phase_on: on_off("Phaser", true),
            phase_rate: FloatParam::new(
                "Rate",
                0.35,
                FloatRange::Skewed { min: 0.03, max: 6.0, factor: FloatRange::skew_factor(-2.0) },
            )
            .with_smoother(SmoothingStyle::Linear(50.0))
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),
            phase_depth: knob_0_10("Depth", 7.0),
            phase_res: knob_0_10("Resonance", 4.0),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
        }
    }
}

impl Default for Mirage {
    fn default() -> Self {
        Self {
            params: Arc::new(MirageParams::default()),
            sample_rate: 48000.0,
            input_channels: 2,
            lines: [DelayLine::new(16), DelayLine::new(16)],
            tone: [OnePole::default(); 2],
            low_cut: [OnePole::default(); 2],
            phasers: [Phaser::new(6), Phaser::new(6)],
            phase_lfo: [Lfo::with_phase(0.0), Lfo::with_phase(0.25)],
            mod_lfo: [Lfo::with_phase(0.0), Lfo::with_phase(0.37)],
            send: Smoother::new(SmoothingStyle::Linear(15.0)),
            phase_amt: Smoother::new(SmoothingStyle::Linear(40.0)),
            time_samples: 0.0,
            glide: 0.0,
            meters: Arc::new(Meters::default()),
        }
    }
}

impl Plugin for Mirage {
    const NAME: &'static str = "PowerG Mirage";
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
        editor::create(self.params.clone(), self.meters.clone())
    }

    fn initialize(&mut self, layout: &AudioIOLayout, config: &BufferConfig, _ctx: &mut impl InitContext<Self>) -> bool {
        let sr = config.sample_rate;
        self.sample_rate = sr;
        self.input_channels = layout.main_input_channels.map_or(1, |c| c.get() as usize);
        // Room for the longest time plus modulation.
        let len = ((MAX_TIME_MS + 10.0) * 0.001 * sr) as usize;
        self.lines = [DelayLine::new(len), DelayLine::new(len)];
        for lc in self.low_cut.iter_mut() {
            lc.set_cutoff(110.0, sr);
        }
        for l in self.mod_lfo.iter_mut() {
            l.set_rate(0.6, sr);
        }
        self.glide = (-1.0 / (0.09 * sr)).exp();
        true
    }

    fn reset(&mut self) {
        for i in 0..2 {
            self.lines[i].reset();
            self.tone[i].reset();
            self.low_cut[i].reset();
            self.phasers[i].reset();
        }
        self.time_samples = self.params.time.value() * 0.001 * self.sample_rate;
        self.send.reset(if self.params.bypass.value() { 0.0 } else { 1.0 });
        self.phase_amt.reset(if self.params.phase_on.value() { 1.0 } else { 0.0 });
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let sr = self.sample_rate;
        let p = &self.params;
        self.send.set_target(sr, if p.bypass.value() { 0.0 } else { 1.0 });
        self.phase_amt.set_target(sr, if p.phase_on.value() { 1.0 } else { 0.0 });
        let ping_pong = p.ping_pong.value();
        // Tone: repeats from dark (1.4 kHz) to full range (14 kHz).
        let tone_hz = 1400.0 * 10f32.powf(p.tone.value() / 10.0);
        for t in self.tone.iter_mut() {
            t.set_cutoff(tone_hz, sr);
        }
        let target = p.time.value() * 0.001 * sr;
        let stereo_in = self.input_channels >= 2;
        let channels = buffer.channels();
        let (mut peak_l, mut peak_r) = (0.0f32, 0.0f32);
        let mut sweep_now = 0.0;

        for mut frame in buffer.iter_samples() {
            let fb_knob = p.feedback.smoothed.next();
            let mix = p.mix.smoothed.next() / 10.0;
            let modu = p.modulation.smoothed.next() / 10.0;
            let rate = p.phase_rate.smoothed.next();
            let depth = p.phase_depth.smoothed.next() / 10.0;
            let res = p.phase_res.smoothed.next() / 10.0;
            let send = self.send.next();
            let ph_amt = self.phase_amt.next();
            self.time_samples = target + self.glide * (self.time_samples - target);

            // 0..10 -> 0..1.0; the soft clip and tone filter keep 10 a long, singing hold.
            let fb = (fb_knob / 10.0).powf(1.1);
            let mod_depth = modu * modu * 0.0025 * sr; // up to 2.5 ms of gentle drift

            let in_l = frame.get_mut(0).map_or(0.0, |s| *s);
            let in_r = if stereo_in { frame.get_mut(1).map_or(in_l, |s| *s) } else { in_l };

            // Read both lines first.
            let mut wet = [0.0f32; 2];
            for (i, w) in wet.iter_mut().enumerate() {
                let d = self.time_samples + mod_depth * (1.0 + self.mod_lfo[i].tick());
                let raw = self.lines[i].read(d.max(1.0));
                *w = self.tone[i].lowpass(self.low_cut[i].highpass(raw));
            }
            // Write: ping-pong sends the mono input into the left line and crosses the feedback.
            let (w_l, w_r) = if ping_pong {
                (0.5 * (in_l + in_r) * send + wet[1] * fb, wet[0] * fb)
            } else {
                (in_l * send + wet[0] * fb, in_r * send + wet[1] * fb)
            };
            self.lines[0].write(shaper::soft_clip(w_l * 0.8) / 0.8);
            self.lines[1].write(shaper::soft_clip(w_r * 0.8) / 0.8);

            // Phaser on the echoes only, the two sides swept a quarter cycle apart.
            for (i, w) in wet.iter_mut().enumerate() {
                self.phase_lfo[i].set_rate(rate, sr);
                let s = 0.5 + 0.5 * depth * self.phase_lfo[i].tick();
                if i == 0 {
                    sweep_now = s;
                }
                let phased = self.phasers[i].process(*w, s, res * 0.85, sr) * 1.6;
                *w += (phased - *w) * ph_amt;
            }
            peak_l = peak_l.max(wet[0].abs());
            peak_r = peak_r.max(wet[1].abs());

            let gain = mix * 1.3;
            if channels >= 2 {
                if let Some(s) = frame.get_mut(0) {
                    *s = in_l + wet[0] * gain;
                }
                if let Some(s) = frame.get_mut(1) {
                    *s = in_r + wet[1] * gain;
                }
            } else if let Some(s) = frame.get_mut(0) {
                *s = in_l + 0.5 * (wet[0] + wet[1]) * gain * 1.4;
            }
        }
        let m = &self.meters;
        let decay = |a: &AtomicF32, v: f32| a.store(v.max(a.load(Ordering::Relaxed) * 0.88), Ordering::Relaxed);
        decay(&m.wet_l, peak_l);
        decay(&m.wet_r, peak_r);
        m.sweep.store(sweep_now, Ordering::Relaxed);
        ProcessStatus::Normal
    }
}

impl ClapPlugin for Mirage {
    const CLAP_ID: &'static str = "com.powerg-rage.mirage";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Premium stereo delay with a built-in phaser");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Delay, ClapFeature::Phaser, ClapFeature::Mono, ClapFeature::Stereo];
}

impl Vst3Plugin for Mirage {
    const VST3_CLASS_ID: [u8; 16] = *b"PGRageMirageDly1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Delay, Vst3SubCategory::Modulation, Vst3SubCategory::Stereo];
}

nih_export_clap!(Mirage);
nih_export_vst3!(Mirage);

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48000.0;

    fn with(params: MirageParams) -> Mirage {
        let p = Mirage { params: Arc::new(params), ..Default::default() };
        let ps = &p.params;
        for f in [&ps.feedback, &ps.mix, &ps.modulation, &ps.phase_rate, &ps.phase_depth, &ps.phase_res, &ps.tone] {
            rage_test::reset_smoother(f, SR);
        }
        p
    }

    fn plugin() -> Mirage {
        with(MirageParams::default())
    }

    #[test]
    fn processes_a_riff_cleanly_on_all_layouts() {
        let input = rage_test::guitar::chug_riff(SR);
        for channels in [1, 2] {
            let out = rage_test::render(&mut plugin(), &input, channels, SR);
            rage_test::assert_sane(&out);
            for ch in &out {
                assert!(rage_test::peak(ch) < 0.8, "too hot: {}", rage_test::peak(ch));
                assert!(rage_test::rms(ch) > 0.02, "too quiet: {}", rage_test::rms(ch));
            }
        }
    }

    #[test]
    fn ping_pong_alternates_sides() {
        let mut impulse = vec![0.0; 48000];
        impulse[100] = 1.0;
        let params =
            MirageParams { phase_on: on_off("Phaser", false), modulation: knob_0_10("Mod", 0.0), ..Default::default() };
        let out = rage_test::render(&mut with(params), &impulse, 2, SR);
        let t = (0.42 * SR) as usize;
        let win = |ch: &Vec<f32>, at: usize| rage_test::peak(&ch[at + 100 - 300..at + 100 + 300]);
        // First echo on the left only, second on the right only.
        assert!(win(&out[0], t) > 0.05 && win(&out[1], t) < 0.01, "first echo should be left");
        assert!(win(&out[1], 2 * t) > 0.02 && win(&out[0], 2 * t) < 0.01, "second echo should be right");
    }

    #[test]
    fn max_feedback_and_resonance_stay_bounded() {
        let params = MirageParams {
            feedback: knob_0_10("Feedback", 10.0),
            phase_res: knob_0_10("Resonance", 10.0),
            mix: knob_0_10("Mix", 10.0),
            ..Default::default()
        };
        let mut input = rage_test::guitar::chug_riff(SR);
        input.extend(std::iter::repeat_n(0.0, (8.0 * SR) as usize));
        let out = rage_test::render(&mut with(params), &input, 2, SR);
        rage_test::assert_sane(&out);
    }

    /// `RAGE_DEMO=1 cargo test -p mirage demo` writes target/demo/mirage.wav
    #[test]
    fn demo() {
        if std::env::var("RAGE_DEMO").is_err() {
            return;
        }
        let mut input = rage_test::guitar::jazz_chords(SR);
        input.extend(std::iter::repeat_n(0.0, (3.0 * SR) as usize));
        let params =
            MirageParams { mix: knob_0_10("Mix", 4.5), feedback: knob_0_10("Feedback", 5.5), ..Default::default() };
        let out = rage_test::render(&mut with(params), &input, 2, SR);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/demo");
        rage_test::write_wav(&dir.join("mirage.wav"), &out, SR);
    }
}
