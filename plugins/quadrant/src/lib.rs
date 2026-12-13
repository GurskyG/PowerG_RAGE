//! # PowerG Quadrant
//!
//! A four-slot stereo impulse-response loader for amp sims and your own (AI-generated) cab IRs.
//! Each slot has its own IR, level, constant-power pan, a 0–35 ms delay (for Haas-style width or
//! mic-distance phase tricks), a 12 dB/oct low cut and high cut, and a polarity flip.
//!
//! ```text
//!            ┌> slot 1: IR ─> DELAY ─> LOW CUT ─> HIGH CUT ─> Ø ─> LEVEL ─> PAN ─┐
//! in (mono) ─┼> slot 2: ...                                                      ├─(+)─> OUTPUT ─> L/R
//!            ├> slot 3: ...                                                      │
//!            └> slot 4: ...                                                      ┘
//! ```
//!
//! IRs load on a helper thread and are swapped in without allocating on the audio thread
//! (`rage_dsp::cab`). Paths are saved with the DAW project.

use nih_plug::prelude::*;
use parking_lot::RwLock;
use rage_dsp::cab::{self, CabEngine, CabLoader};
use rage_dsp::{ir, pan_gains, Biquad, DelayLine};
use std::sync::atomic::Ordering;
use std::sync::Arc;

mod editor;

pub const SLOTS: usize = 4;
pub const MAX_DELAY_MS: f32 = 35.0;
pub const LOW_CUT_RANGE: (f32, f32) = (20.0, 500.0);
pub const HIGH_CUT_RANGE: (f32, f32) = (2000.0, 20000.0);
/// IRs are normalised to unit energy, which is loud; this brings a slot back to a sensible level.
const IR_TRIM: f32 = 0.18;

/// Built-in voicings, one per slot, so the plugin makes a good sound before you load anything.
type IrFn = fn(f32) -> Vec<f32>;

const DEFAULTS: [(IrFn, &str); SLOTS] = [
    (ir::default_cab, "Built-in V4x12"),
    (ir::default_cab_warm, "Built-in Open 2x12"),
    (ir::default_cab_1x12, "Built-in Box 1x12"),
    (ir::default_cab_dark, "Built-in Dark 4x12"),
];

/// Live values for the UI.
#[derive(Default)]
pub struct Meters {
    pub slot: [AtomicF32; SLOTS],
    pub out_l: AtomicF32,
    pub out_r: AtomicF32,
}

struct Slot {
    cab: CabEngine,
    line: DelayLine,
    low_cut: [Biquad; 1],
    high_cut: [Biquad; 1],
    gain: Smoother<f32>,
}

pub struct Quadrant {
    params: Arc<QuadrantParams>,
    sample_rate: f32,
    input_channels: usize,
    slots: Vec<Slot>,
    loaders: [Arc<CabLoader>; SLOTS],
    active: Smoother<f32>,
    countdown: u32,
    meters: Arc<Meters>,
}

#[derive(Params)]
pub struct SlotParams {
    #[id = "on"]
    pub on: BoolParam,
    #[id = "level"]
    pub level: FloatParam,
    #[id = "pan"]
    pub pan: FloatParam,
    #[id = "delay"]
    pub delay: FloatParam,
    #[id = "lowcut"]
    pub low_cut: FloatParam,
    #[id = "highcut"]
    pub high_cut: FloatParam,
    #[id = "invert"]
    pub invert: BoolParam,
}

impl SlotParams {
    pub fn new(on: bool, pan: f32) -> Self {
        Self {
            on: BoolParam::new("On", on),
            level: FloatParam::new("Level", 0.0, FloatRange::Linear { min: -36.0, max: 6.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            pan: FloatParam::new("Pan", pan, FloatRange::Linear { min: -100.0, max: 100.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_value_to_string(Arc::new(|v| {
                    if v.abs() < 0.5 {
                        "C".into()
                    } else if v < 0.0 {
                        format!("L{:.0}", -v)
                    } else {
                        format!("R{v:.0}")
                    }
                })),
            delay: FloatParam::new("Delay", 0.0, FloatRange::Linear { min: 0.0, max: MAX_DELAY_MS })
                .with_smoother(SmoothingStyle::Linear(60.0))
                .with_unit(" ms")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            low_cut: FloatParam::new(
                "Low Cut",
                LOW_CUT_RANGE.0,
                FloatRange::Skewed {
                    min: LOW_CUT_RANGE.0,
                    max: LOW_CUT_RANGE.1,
                    factor: FloatRange::skew_factor(-1.5),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(40.0))
            .with_value_to_string(Arc::new(|v| {
                if v <= LOW_CUT_RANGE.0 + 0.5 {
                    "Off".into()
                } else {
                    format!("{v:.0} Hz")
                }
            })),
            high_cut: FloatParam::new(
                "High Cut",
                HIGH_CUT_RANGE.1,
                FloatRange::Skewed {
                    min: HIGH_CUT_RANGE.0,
                    max: HIGH_CUT_RANGE.1,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(40.0))
            .with_value_to_string(Arc::new(|v| {
                if v >= HIGH_CUT_RANGE.1 - 1.0 {
                    "Off".into()
                } else {
                    format!("{:.1}k", v / 1000.0)
                }
            })),
            invert: BoolParam::new("Phase Invert", false),
        }
    }
}

#[derive(Params)]
pub struct QuadrantParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<nih_plug_egui::EguiState>,
    /// IR file per slot ("" = the slot's built-in voicing). Saved with the DAW project.
    #[persist = "ir-1"]
    pub ir_1: Arc<RwLock<String>>,
    #[persist = "ir-2"]
    pub ir_2: Arc<RwLock<String>>,
    #[persist = "ir-3"]
    pub ir_3: Arc<RwLock<String>>,
    #[persist = "ir-4"]
    pub ir_4: Arc<RwLock<String>>,

    /// Parameter ids get the slot number appended: `level_1` ... `level_4`.
    #[nested(array, group = "Slot")]
    pub slots: [SlotParams; SLOTS],

    #[id = "output"]
    pub output: FloatParam,
    #[id = "bypass"]
    pub bypass: BoolParam,
}

impl QuadrantParams {
    pub fn ir_path(&self, i: usize) -> &RwLock<String> {
        [&self.ir_1, &self.ir_2, &self.ir_3, &self.ir_4][i]
    }
}

impl Default for QuadrantParams {
    fn default() -> Self {
        Self {
            editor_state: nih_plug_egui::EguiState::from_size(editor::WIDTH, editor::HEIGHT),
            ir_1: Default::default(),
            ir_2: Default::default(),
            ir_3: Default::default(),
            ir_4: Default::default(),
            // Two cabs spread left and right out of the box; slots 3 and 4 wait, centred.
            slots: [
                SlotParams::new(true, -60.0),
                SlotParams::new(true, 60.0),
                SlotParams::new(false, 0.0),
                SlotParams::new(false, 0.0),
            ],
            output: FloatParam::new("Output", 0.0, FloatRange::Linear { min: -24.0, max: 12.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
        }
    }
}

impl Default for Quadrant {
    fn default() -> Self {
        let mut slots = Vec::with_capacity(SLOTS);
        let loaders: [Arc<CabLoader>; SLOTS] = std::array::from_fn(|i| {
            let (engine, loader) = cab::new_with_default(48000.0, DEFAULTS[i].0, DEFAULTS[i].1);
            slots.push(Slot {
                cab: engine,
                line: DelayLine::new(16),
                low_cut: [Biquad::default()],
                high_cut: [Biquad::default()],
                gain: Smoother::new(SmoothingStyle::Linear(20.0)),
            });
            loader
        });
        Self {
            params: Arc::new(QuadrantParams::default()),
            sample_rate: 48000.0,
            input_channels: 1,
            slots,
            loaders,
            active: Smoother::new(SmoothingStyle::Linear(20.0)),
            countdown: 0,
            meters: Arc::new(Meters::default()),
        }
    }
}

/// On/off and polarity as one gain, so both switch without clicks.
fn slot_gain(p: &SlotParams) -> f32 {
    match (p.on.value(), p.invert.value()) {
        (false, _) => 0.0,
        (true, false) => 1.0,
        (true, true) => -1.0,
    }
}

impl Quadrant {
    fn update_filters(&mut self, smoothed: bool) {
        let sr = self.sample_rate;
        for (s, p) in self.slots.iter_mut().zip(self.params.slots.iter()) {
            let (lc, hc) = if smoothed {
                (p.low_cut.smoothed.next(), p.high_cut.smoothed.next())
            } else {
                (p.low_cut.value(), p.high_cut.value())
            };
            s.low_cut[0].set_highpass(lc, 0.707, sr);
            s.high_cut[0].set_lowpass(hc, 0.707, sr);
        }
    }

    fn latency() -> u32 {
        // Convolver block, plus one sample from the delay line read.
        rage_dsp::Convolver::BLOCK as u32 + 1
    }
}

impl Plugin for Quadrant {
    const NAME: &'static str = "PowerG Quadrant";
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
    ];
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        editor::create(self.params.clone(), self.meters.clone(), self.loaders.clone())
    }

    fn initialize(
        &mut self,
        layout: &AudioIOLayout,
        config: &BufferConfig,
        context: &mut impl InitContext<Self>,
    ) -> bool {
        let sr = config.sample_rate;
        self.sample_rate = sr;
        self.input_channels = layout.main_input_channels.map_or(1, |c| c.get() as usize);
        let len = (MAX_DELAY_MS * 0.001 * sr) as usize + 8;
        for (i, s) in self.slots.iter_mut().enumerate() {
            // Restore the slot's saved IR (or its built-in voicing) at this sample rate.
            self.loaders[i].set_path(&self.params.ir_path(i).read());
            s.cab.rebuild(&self.loaders[i], sr);
            s.line = DelayLine::new(len);
        }
        self.update_filters(false);
        context.set_latency_samples(Self::latency());
        true
    }

    fn reset(&mut self) {
        for (s, p) in self.slots.iter_mut().zip(self.params.slots.iter()) {
            s.cab.reset();
            s.line.reset();
            s.low_cut[0].reset();
            s.high_cut[0].reset();
            s.gain.reset(slot_gain(p));
        }
        self.active.reset(if self.params.bypass.value() { 0.0 } else { 1.0 });
        self.countdown = 0;
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let sr = self.sample_rate;
        let ms = 0.001 * sr;
        self.active.set_target(sr, if self.params.bypass.value() { 0.0 } else { 1.0 });
        for (s, p) in self.slots.iter_mut().zip(self.params.slots.iter()) {
            s.cab.poll();
            s.gain.set_target(sr, slot_gain(p));
        }
        let stereo_in = self.input_channels >= 2;
        let mut slot_peak = [0.0f32; SLOTS];
        let (mut pk_l, mut pk_r) = (0.0f32, 0.0f32);

        for mut frame in buffer.iter_samples() {
            if self.countdown == 0 {
                self.update_filters(true);
                for p in self.params.slots.iter() {
                    for _ in 0..15 {
                        p.low_cut.smoothed.next();
                        p.high_cut.smoothed.next();
                    }
                }
                self.countdown = 16;
            }
            self.countdown -= 1;

            let in_l = frame.get_mut(0).map_or(0.0, |s| *s);
            let in_r = if stereo_in { frame.get_mut(1).map_or(in_l, |s| *s) } else { in_l };
            let x = if stereo_in { 0.5 * (in_l + in_r) } else { in_l };
            let (mut out_l, mut out_r) = (0.0f32, 0.0f32);
            for (i, (s, p)) in self.slots.iter_mut().zip(self.params.slots.iter()).enumerate() {
                let level = rage_dsp::db_to_gain(p.level.smoothed.next());
                let pan = p.pan.smoothed.next() / 100.0;
                let delay = p.delay.smoothed.next();
                let g = s.gain.next();
                // Keep the convolver running even when off so switching on is seamless.
                let y = s.cab.process(x) * IR_TRIM;
                s.line.write(y);
                let v = s.line.read((delay * ms).max(1.0));
                let v = s.high_cut[0].process(s.low_cut[0].process(v)) * level * g;
                slot_peak[i] = slot_peak[i].max(v.abs());
                let (gl, gr) = pan_gains(pan);
                out_l += v * gl;
                out_r += v * gr;
            }
            let out = rage_dsp::db_to_gain(self.params.output.smoothed.next());
            let a = self.active.next();
            let (yl, yr) = (in_l + (out_l * out - in_l) * a, in_r + (out_r * out - in_r) * a);
            pk_l = pk_l.max(yl.abs());
            pk_r = pk_r.max(yr.abs());
            if let Some(s) = frame.get_mut(0) {
                *s = yl;
            }
            if let Some(s) = frame.get_mut(1) {
                *s = yr;
            }
        }
        let m = &self.meters;
        let decay = |a: &AtomicF32, v: f32| a.store(v.max(a.load(Ordering::Relaxed) * 0.9), Ordering::Relaxed);
        for (a, v) in m.slot.iter().zip(slot_peak) {
            decay(a, v);
        }
        decay(&m.out_l, pk_l);
        decay(&m.out_r, pk_r);
        ProcessStatus::Normal
    }
}

impl ClapPlugin for Quadrant {
    const CLAP_ID: &'static str = "com.powerg-rage.quadrant";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Four-slot stereo impulse response loader");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Mono, ClapFeature::Stereo];
}

impl Vst3Plugin for Quadrant {
    const VST3_CLASS_ID: [u8; 16] = *b"PGRageQuadrantIR";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Stereo];
}

nih_export_clap!(Quadrant);
nih_export_vst3!(Quadrant);

#[cfg(test)]
mod tests {
    use super::*;
    use rage_dsp::{shaper, Biquad};

    const SR: f32 = 48000.0;

    /// A quick amp-without-cab stand-in: tight, driven and fizzy, like a real amp's line out.
    fn amp_di(sr: f32) -> Vec<f32> {
        let mut hp = Biquad::default();
        hp.set_highpass(110.0, 0.7, sr);
        rage_test::guitar::chug_riff(sr)
            .into_iter()
            .map(|x| shaper::soft_clip(shaper::soft_clip(hp.process(x) * 30.0) * 3.0) * 0.5)
            .collect()
    }

    fn with(slots: [SlotParams; SLOTS]) -> Quadrant {
        let p = Quadrant { params: Arc::new(QuadrantParams { slots, ..Default::default() }), ..Default::default() };
        for s in p.params.slots.iter() {
            for f in [&s.level, &s.pan, &s.delay, &s.low_cut, &s.high_cut] {
                rage_test::reset_smoother(f, SR);
            }
        }
        rage_test::reset_smoother(&p.params.output, SR);
        p
    }

    fn default_slots() -> [SlotParams; SLOTS] {
        QuadrantParams::default().slots
    }

    #[test]
    fn default_spreads_two_cabs_at_a_good_level() {
        let out = rage_test::render(&mut with(default_slots()), &amp_di(SR), 2, SR);
        rage_test::assert_sane(&out);
        for ch in &out {
            let (pk, rms) = (rage_test::peak(ch), rage_test::rms(ch));
            assert!(pk < 0.8 && rms > 0.02, "peak {pk} rms {rms}");
        }
        assert_ne!(out[0], out[1], "two different cabs panned apart should be stereo");
    }

    #[test]
    fn hard_pan_left_silences_right() {
        let slots = [
            SlotParams::new(true, -100.0),
            SlotParams::new(false, 0.0),
            SlotParams::new(false, 0.0),
            SlotParams::new(false, 0.0),
        ];
        let out = rage_test::render(&mut with(slots), &amp_di(SR), 2, SR);
        assert!(rage_test::peak(&out[0]) > 0.05);
        assert!(rage_test::peak(&out[1]) < 1e-4);
    }

    #[test]
    fn slot_delay_shifts_the_sound() {
        let mut impulse = vec![0.0; 9600];
        impulse[100] = 1.0;
        let render = |ms: f32| {
            let mut s = SlotParams::new(true, 0.0);
            s.delay = FloatParam::new("Delay", ms, FloatRange::Linear { min: 0.0, max: MAX_DELAY_MS });
            let slots = [s, SlotParams::new(false, 0.0), SlotParams::new(false, 0.0), SlotParams::new(false, 0.0)];
            let out = rage_test::render(&mut with(slots), &impulse, 2, SR);
            out[0].iter().enumerate().fold((0, 0.0f32), |b, (i, v)| if v.abs() > b.1 { (i, v.abs()) } else { b }).0
        };
        let shift = render(35.0) as i64 - render(0.0) as i64;
        assert!((shift - (0.035 * SR) as i64).abs() <= 2, "shift {shift}");
    }

    #[test]
    fn cuts_and_polarity_work() {
        // Two identical centred slots, one inverted, cancel completely.
        let mut b = SlotParams::new(true, 0.0);
        b.invert = BoolParam::new("Phase Invert", true);
        let slots = [SlotParams::new(true, 0.0), b, SlotParams::new(false, 0.0), SlotParams::new(false, 0.0)];
        let mut p = with(slots);
        // Make slot 2 use the same IR as slot 1.
        let input = amp_di(SR);
        let out = {
            let (engine, loader) = cab::new_with_default(SR, ir::default_cab, "x");
            p.slots[1].cab = engine;
            p.loaders[1] = loader;
            rage_test::render(&mut p, &input, 2, SR)
        };
        assert!(rage_test::peak(&out[0]) < 1e-3, "inverted twin should cancel: {}", rage_test::peak(&out[0]));

        // A 500 Hz low cut and 2 kHz high cut take a lot of energy out of a fizzy amp.
        let mut s = SlotParams::new(true, 0.0);
        s.low_cut = FloatParam::new("Low Cut", 500.0, FloatRange::Linear { min: 20.0, max: 500.0 });
        s.high_cut = FloatParam::new("High Cut", 2000.0, FloatRange::Linear { min: 2000.0, max: 20000.0 });
        let cut = rage_test::render(
            &mut with([s, SlotParams::new(false, 0.0), SlotParams::new(false, 0.0), SlotParams::new(false, 0.0)]),
            &input,
            2,
            SR,
        );
        let open = rage_test::render(
            &mut with([
                SlotParams::new(true, 0.0),
                SlotParams::new(false, 0.0),
                SlotParams::new(false, 0.0),
                SlotParams::new(false, 0.0),
            ]),
            &input,
            2,
            SR,
        );
        assert!(rage_test::rms(&cut[0]) < 0.7 * rage_test::rms(&open[0]));
    }

    /// `RAGE_DEMO=1 cargo test -p quadrant demo` writes target/demo/quadrant_*.wav
    #[test]
    fn demo() {
        if std::env::var("RAGE_DEMO").is_err() {
            return;
        }
        let input = amp_di(SR);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/demo");
        // One cab, centred.
        let single = [
            SlotParams::new(true, 0.0),
            SlotParams::new(false, 0.0),
            SlotParams::new(false, 0.0),
            SlotParams::new(false, 0.0),
        ];
        let out = rage_test::render(&mut with(single), &input, 2, SR);
        rage_test::write_wav(&dir.join("quadrant_single.wav"), &out, SR);
        // Wall of sound: all four voicings, spread, slot 4 delayed 18 ms for width.
        let mut s4 = SlotParams::new(true, 85.0);
        s4.delay = FloatParam::new("Delay", 18.0, FloatRange::Linear { min: 0.0, max: MAX_DELAY_MS });
        s4.level = FloatParam::new("Level", -4.0, FloatRange::Linear { min: -36.0, max: 6.0 });
        let mut s3 = SlotParams::new(true, -85.0);
        s3.level = FloatParam::new("Level", -3.0, FloatRange::Linear { min: -36.0, max: 6.0 });
        s3.low_cut = FloatParam::new("Low Cut", 140.0, FloatRange::Linear { min: 20.0, max: 500.0 });
        let wide = [SlotParams::new(true, -45.0), SlotParams::new(true, 45.0), s3, s4];
        let mut p = with(wide);
        p.params = Arc::new(QuadrantParams {
            slots: std::mem::replace(&mut Arc::get_mut(&mut p.params).unwrap().slots, default_slots()),
            output: FloatParam::new("Output", -5.0, FloatRange::Linear { min: -24.0, max: 12.0 }),
            ..Default::default()
        });
        rage_test::reset_smoother(&p.params.output, SR);
        let out = rage_test::render(&mut p, &input, 2, SR);
        rage_test::write_wav(&dir.join("quadrant_wide.wav"), &out, SR);
    }
}
