//! # PowerG Prism
//!
//! A five-band parametric EQ with a live spectrum analyser: low shelf, three fully parametric
//! peaking bands and a high shelf, ±15 dB each. Drag the band nodes on the display or use the
//! knobs underneath.
//!
//! ```text
//! in ─> LOW SHELF ─> LOW-MID ─> MID ─> HIGH-MID ─> HIGH SHELF ─> OUTPUT ─> out
//!                                                                  └─> analyser (UI)
//! ```

use nih_plug::prelude::*;
use rage_dsp::{Biquad, SampleTap};
use std::sync::atomic::Ordering;
use std::sync::Arc;

mod editor;

pub const BANDS: usize = 5;
const SHELF_Q: f32 = 0.71;

/// Live values for the UI.
pub struct Shared {
    pub tap: SampleTap,
    pub sample_rate: AtomicF32,
}

impl Default for Shared {
    fn default() -> Self {
        Self { tap: SampleTap::new(4096), sample_rate: AtomicF32::new(48000.0) }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    LowShelf,
    Peak,
    HighShelf,
}

/// Band layout: kind, name, frequency range and default.
pub const LAYOUT: [(Kind, &str, f32, f32, f32); BANDS] = [
    (Kind::LowShelf, "Low", 30.0, 400.0, 90.0),
    (Kind::Peak, "Low Mid", 80.0, 1000.0, 250.0),
    (Kind::Peak, "Mid", 250.0, 4000.0, 800.0),
    (Kind::Peak, "High Mid", 1000.0, 10000.0, 2800.0),
    (Kind::HighShelf, "High", 2000.0, 18000.0, 7500.0),
];

pub struct Prism {
    params: Arc<PrismParams>,
    sample_rate: f32,
    filters: [[Biquad; BANDS]; 2],
    countdown: u32,
    active: Smoother<f32>,
    shared: Arc<Shared>,
}

#[derive(Params)]
pub struct PrismParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<nih_plug_egui::EguiState>,

    #[id = "b1_gain"]
    pub b1_gain: FloatParam,
    #[id = "b1_freq"]
    pub b1_freq: FloatParam,

    #[id = "b2_gain"]
    pub b2_gain: FloatParam,
    #[id = "b2_freq"]
    pub b2_freq: FloatParam,
    #[id = "b2_q"]
    pub b2_q: FloatParam,

    #[id = "b3_gain"]
    pub b3_gain: FloatParam,
    #[id = "b3_freq"]
    pub b3_freq: FloatParam,
    #[id = "b3_q"]
    pub b3_q: FloatParam,

    #[id = "b4_gain"]
    pub b4_gain: FloatParam,
    #[id = "b4_freq"]
    pub b4_freq: FloatParam,
    #[id = "b4_q"]
    pub b4_q: FloatParam,

    #[id = "b5_gain"]
    pub b5_gain: FloatParam,
    #[id = "b5_freq"]
    pub b5_freq: FloatParam,

    #[id = "output"]
    pub output: FloatParam,
    #[id = "bypass"]
    pub bypass: BoolParam,
}

pub fn gain_param(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: -15.0, max: 15.0 })
        .with_smoother(SmoothingStyle::Linear(30.0))
        .with_unit(" dB")
        .with_value_to_string(Arc::new(|v| if v.abs() < 0.05 { "0.0".into() } else { format!("{v:+.1}") }))
}

pub fn freq_param(name: &str, min: f32, max: f32, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Skewed { min, max, factor: FloatRange::skew_factor(-2.0) })
        .with_smoother(SmoothingStyle::Logarithmic(40.0))
        .with_unit(" Hz")
        .with_value_to_string(Arc::new(|v| if v >= 1000.0 { format!("{:.2}k", v / 1000.0) } else { format!("{v:.0}") }))
}

fn q_param(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Skewed { min: 0.3, max: 6.0, factor: FloatRange::skew_factor(-1.5) })
        .with_smoother(SmoothingStyle::Logarithmic(40.0))
        .with_value_to_string(formatters::v2s_f32_rounded(2))
}

impl Default for PrismParams {
    fn default() -> Self {
        let f = |i: usize, name: &str| freq_param(name, LAYOUT[i].2, LAYOUT[i].3, LAYOUT[i].4);
        Self {
            editor_state: nih_plug_egui::EguiState::from_size(editor::WIDTH, editor::HEIGHT),
            b1_gain: gain_param("Low Gain", 0.0),
            b1_freq: f(0, "Low Freq"),
            b2_gain: gain_param("Low Mid Gain", 0.0),
            b2_freq: f(1, "Low Mid Freq"),
            b2_q: q_param("Low Mid Q", 0.9),
            b3_gain: gain_param("Mid Gain", 0.0),
            b3_freq: f(2, "Mid Freq"),
            b3_q: q_param("Mid Q", 0.9),
            b4_gain: gain_param("High Mid Gain", 0.0),
            b4_freq: f(3, "High Mid Freq"),
            b4_q: q_param("High Mid Q", 0.9),
            b5_gain: gain_param("High Gain", 0.0),
            b5_freq: f(4, "High Freq"),
            output: FloatParam::new("Output", 0.0, FloatRange::Linear { min: -18.0, max: 18.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
        }
    }
}

impl PrismParams {
    /// (gain, freq, q) parameters of band `i`; shelves have no Q.
    pub fn band(&self, i: usize) -> (&FloatParam, &FloatParam, Option<&FloatParam>) {
        match i {
            0 => (&self.b1_gain, &self.b1_freq, None),
            1 => (&self.b2_gain, &self.b2_freq, Some(&self.b2_q)),
            2 => (&self.b3_gain, &self.b3_freq, Some(&self.b3_q)),
            3 => (&self.b4_gain, &self.b4_freq, Some(&self.b4_q)),
            _ => (&self.b5_gain, &self.b5_freq, None),
        }
    }
}

/// Configure one band's filter.
pub fn set_band(f: &mut Biquad, i: usize, gain: f32, freq: f32, q: f32, sr: f32) {
    match LAYOUT[i].0 {
        Kind::LowShelf => f.set_low_shelf(freq, SHELF_Q, gain, sr),
        Kind::Peak => f.set_peaking(freq, q, gain, sr),
        Kind::HighShelf => f.set_high_shelf(freq, SHELF_Q, gain, sr),
    }
}

impl Default for Prism {
    fn default() -> Self {
        Self {
            params: Arc::new(PrismParams::default()),
            sample_rate: 48000.0,
            filters: [[Biquad::default(); BANDS]; 2],
            countdown: 0,
            active: Smoother::new(SmoothingStyle::Linear(20.0)),
            shared: Arc::new(Shared::default()),
        }
    }
}

impl Prism {
    fn update_filters(&mut self, values: &[(f32, f32, f32); BANDS]) {
        for ch in self.filters.iter_mut() {
            for (i, f) in ch.iter_mut().enumerate() {
                let (g, fr, q) = values[i];
                set_band(f, i, g, fr, q, self.sample_rate);
            }
        }
    }

    fn values(&self, smoothed: bool) -> [(f32, f32, f32); BANDS] {
        std::array::from_fn(|i| {
            let (g, f, q) = self.params.band(i);
            if smoothed {
                (g.smoothed.next(), f.smoothed.next(), q.map_or(SHELF_Q, |q| q.smoothed.next()))
            } else {
                (g.value(), f.value(), q.map_or(SHELF_Q, |q| q.value()))
            }
        })
    }
}

impl Plugin for Prism {
    const NAME: &'static str = "PowerG Prism";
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
        editor::create(self.params.clone(), self.shared.clone())
    }

    fn initialize(
        &mut self,
        _layout: &AudioIOLayout,
        config: &BufferConfig,
        _ctx: &mut impl InitContext<Self>,
    ) -> bool {
        self.sample_rate = config.sample_rate;
        self.shared.sample_rate.store(config.sample_rate, Ordering::Relaxed);
        let v = self.values(false);
        self.update_filters(&v);
        true
    }

    fn reset(&mut self) {
        for ch in self.filters.iter_mut() {
            for f in ch.iter_mut() {
                f.reset();
            }
        }
        self.countdown = 0;
        self.active.reset(if self.params.bypass.value() { 0.0 } else { 1.0 });
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let sr = self.sample_rate;
        self.active.set_target(sr, if self.params.bypass.value() { 0.0 } else { 1.0 });
        for mut frame in buffer.iter_samples() {
            if self.countdown == 0 {
                // Advance the smoothers 16 samples at a time; coefficients follow them.
                let v = self.values(true);
                for i in 0..BANDS {
                    let (g, f, q) = self.params.band(i);
                    for _ in 0..15 {
                        g.smoothed.next();
                        f.smoothed.next();
                        if let Some(q) = q {
                            q.smoothed.next();
                        }
                    }
                }
                self.update_filters(&v);
                self.countdown = 16;
            }
            self.countdown -= 1;
            let out_gain = rage_dsp::db_to_gain(self.params.output.smoothed.next());
            let active = self.active.next();
            let mut mono = 0.0;
            let n = frame.len();
            for (c, s) in frame.iter_mut().enumerate() {
                let Some(ch) = self.filters.get_mut(c) else { break };
                let dry = *s;
                let mut y = dry;
                for f in ch.iter_mut() {
                    y = f.process(y);
                }
                y *= out_gain;
                *s = dry + (y - dry) * active;
                mono += *s;
            }
            self.shared.tap.push(mono / n.max(1) as f32);
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for Prism {
    const CLAP_ID: &'static str = "com.powerg-rage.prism";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Five-band parametric EQ with analyser");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Equalizer, ClapFeature::Mono, ClapFeature::Stereo];
}

impl Vst3Plugin for Prism {
    const VST3_CLASS_ID: [u8; 16] = *b"PGRagePrismEQ5b1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Eq];
}

nih_export_clap!(Prism);
nih_export_vst3!(Prism);

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48000.0;

    fn with(params: PrismParams) -> Prism {
        let p = Prism { params: Arc::new(params), ..Default::default() };
        for i in 0..BANDS {
            let (g, f, q) = p.params.band(i);
            rage_test::reset_smoother(g, SR);
            rage_test::reset_smoother(f, SR);
            if let Some(q) = q {
                rage_test::reset_smoother(q, SR);
            }
        }
        rage_test::reset_smoother(&p.params.output, SR);
        p
    }

    fn sine(f: f32) -> Vec<f32> {
        (0..24000).map(|n| (std::f32::consts::TAU * f * n as f32 / SR).sin() * 0.25).collect()
    }

    #[test]
    fn flat_by_default() {
        let input = rage_test::guitar::chug_riff(SR);
        let out = rage_test::render(&mut with(Default::default()), &input, 1, SR);
        let diff = input.iter().zip(&out[0]).fold(0.0f32, |a, (x, y)| a.max((x - y).abs()));
        assert!(diff < 1e-3, "default EQ should be transparent, diff {diff}");
        assert!(rage_test::peak(&out[0]) < 0.8 && rage_test::rms(&out[0]) > 0.02);
    }

    #[test]
    fn mid_band_boosts_its_frequency() {
        let params = PrismParams { b3_gain: gain_param("Mid Gain", 12.0), ..Default::default() };
        let out = rage_test::render(&mut with(params), &sine(800.0), 2, SR);
        let gain_db = rage_dsp::gain_to_db(rage_test::peak(&out[0][12000..]) / 0.25);
        assert!((gain_db - 12.0).abs() < 0.5, "got {gain_db} dB");
        assert_eq!(out[0], out[1]);
    }

    #[test]
    fn shelves_cut_the_extremes() {
        let params = PrismParams {
            b1_gain: gain_param("Low Gain", -12.0),
            b5_gain: gain_param("High Gain", -12.0),
            ..Default::default()
        };
        for (f, expect) in [(40.0, -11.0), (1000.0, 0.0), (15000.0, -11.0)] {
            let out = rage_test::render(&mut with(params_clone(&params)), &sine(f), 1, SR);
            let db = rage_dsp::gain_to_db(rage_test::peak(&out[0][12000..]) / 0.25);
            assert!((db - expect).abs() < 1.5, "{f} Hz: {db} dB");
        }
    }

    fn params_clone(p: &PrismParams) -> PrismParams {
        PrismParams {
            b1_gain: gain_param("Low Gain", p.b1_gain.value()),
            b5_gain: gain_param("High Gain", p.b5_gain.value()),
            ..Default::default()
        }
    }

    /// `RAGE_DEMO=1 cargo test -p prism demo` writes target/demo/prism_{flat,eq}.wav
    #[test]
    fn demo() {
        if std::env::var("RAGE_DEMO").is_err() {
            return;
        }
        // A "mid push" lead voicing: tighter lows, more body and bite, smoother top.
        let params = PrismParams {
            b1_gain: gain_param("Low Gain", -6.0),
            b1_freq: freq_param("Low Freq", 30.0, 400.0, 120.0),
            b2_gain: gain_param("Low Mid Gain", -3.0),
            b3_gain: gain_param("Mid Gain", 7.0),
            b3_freq: freq_param("Mid Freq", 250.0, 4000.0, 900.0),
            b4_gain: gain_param("High Mid Gain", 4.0),
            b5_gain: gain_param("High Gain", -8.0),
            ..Default::default()
        };
        let input = rage_test::guitar::jazz_chords(SR);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/demo");
        let out = rage_test::render(&mut with(params), &input, 2, SR);
        rage_test::write_wav(&dir.join("prism_eq.wav"), &out, SR);
        rage_test::write_wav(&dir.join("prism_flat.wav"), &[input.clone(), input], SR);
    }
}
