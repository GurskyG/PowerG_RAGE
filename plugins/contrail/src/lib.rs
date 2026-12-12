//! # PowerG Contrail
//!
//! A lush stereo flanger: a very short delay swept by an LFO and mixed back with the dry signal,
//! carving a comb of notches that glide up and down like the roar of a passing jet. REGEN feeds
//! the output back for a metallic, resonant sweep (negative values give the hollow, inverted
//! flavour), MANUAL sets where the sweep starts, and WIDTH offsets the two sides' LFOs for a wide
//! stereo swirl. Mix at noon is the classic deepest-notch flange; full wet becomes vibrato.
//!
//! ```text
//! in ─┬────────────────────────────────────────────> dry ──┐
//!     └> (+) ─> delay line (MANUAL + DEPTH · LFO) ─┬> wet ──┴> MIX ─> out (L and R LFOs offset by WIDTH)
//!         ^                                         │
//!         └──────────── REGEN (soft clipped) <──────┘
//! ```

use nih_plug::prelude::*;
use rage_dsp::{shaper, DcBlocker, DelayLine};
use std::sync::atomic::Ordering;
use std::sync::Arc;

mod editor;

/// Longest sweep: MANUAL up to 6 ms plus DEPTH up to 8 ms.
const MAX_DELAY_MS: f32 = 15.0;

/// Values the audio thread publishes for the UI.
#[derive(Default)]
pub struct Meters {
    /// Current delay of each side in ms (drives the comb display).
    pub delay_l: AtomicF32,
    pub delay_r: AtomicF32,
    pub level: AtomicF32,
}

pub struct Contrail {
    params: Arc<ContrailParams>,
    sample_rate: f32,
    input_channels: usize,
    lines: [DelayLine; 2],
    fb_state: [f32; 2],
    dc: [DcBlocker; 2],
    phase: f32,
    send: Smoother<f32>,
    meters: Arc<Meters>,
}

#[derive(Params)]
pub struct ContrailParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<nih_plug_egui::EguiState>,
    #[id = "rate"]
    pub rate: FloatParam,
    #[id = "depth"]
    pub depth: FloatParam,
    #[id = "manual"]
    pub manual: FloatParam,
    #[id = "regen"]
    pub regen: FloatParam,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "width"]
    pub width: FloatParam,
    #[id = "bypass"]
    pub bypass: BoolParam,
}

fn knob_0_10(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 10.0 })
        .with_smoother(SmoothingStyle::Linear(30.0))
        .with_value_to_string(formatters::v2s_f32_rounded(1))
}

impl Default for ContrailParams {
    fn default() -> Self {
        Self {
            editor_state: nih_plug_egui::EguiState::from_size(editor::WIDTH, editor::HEIGHT),
            rate: FloatParam::new(
                "Rate",
                0.22,
                FloatRange::Skewed { min: 0.02, max: 8.0, factor: FloatRange::skew_factor(-2.2) },
            )
            .with_smoother(SmoothingStyle::Linear(50.0))
            .with_unit(" Hz")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),
            depth: knob_0_10("Depth", 7.0),
            manual: FloatParam::new(
                "Manual",
                0.5,
                FloatRange::Skewed { min: 0.1, max: 6.0, factor: FloatRange::skew_factor(-1.5) },
            )
            .with_smoother(SmoothingStyle::Linear(40.0))
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),
            regen: FloatParam::new("Regen", 55.0, FloatRange::Linear { min: -95.0, max: 95.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_rounded(0)),
            mix: knob_0_10("Mix", 5.0),
            width: FloatParam::new("Width", 90.0, FloatRange::Linear { min: 0.0, max: 180.0 })
                .with_smoother(SmoothingStyle::Linear(50.0))
                .with_unit("°")
                .with_value_to_string(formatters::v2s_f32_rounded(0)),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
        }
    }
}

impl Default for Contrail {
    fn default() -> Self {
        Self {
            params: Arc::new(ContrailParams::default()),
            sample_rate: 48000.0,
            input_channels: 2,
            lines: [DelayLine::new(16), DelayLine::new(16)],
            fb_state: [0.0; 2],
            dc: [DcBlocker::default(); 2],
            phase: 0.0,
            send: Smoother::new(SmoothingStyle::Linear(20.0)),
            meters: Arc::new(Meters::default()),
        }
    }
}

/// The sweep shape: a sine bent so it lingers at the short-delay (high notch) end, which is where
/// the ear hears the sweep move fastest. `phase` 0..1, returns 0..1.
#[inline]
fn sweep(phase: f32) -> f32 {
    let s = 0.5 - 0.5 * (phase * std::f32::consts::TAU).cos();
    s * s
}

impl Plugin for Contrail {
    const NAME: &'static str = "PowerG Contrail";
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
        let len = (MAX_DELAY_MS * 0.001 * sr) as usize + 8;
        self.lines = [DelayLine::new(len), DelayLine::new(len)];
        for d in self.dc.iter_mut() {
            d.set_sample_rate(sr);
        }
        true
    }

    fn reset(&mut self) {
        for l in self.lines.iter_mut() {
            l.reset();
        }
        for d in self.dc.iter_mut() {
            d.reset();
        }
        self.fb_state = [0.0; 2];
        self.send.reset(if self.params.bypass.value() { 0.0 } else { 1.0 });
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
        let stereo_in = self.input_channels >= 2;
        let channels = buffer.channels();
        let ms = 0.001 * sr;
        let mut d_now = [0.0f32; 2];
        let mut peak = 0.0f32;

        for mut frame in buffer.iter_samples() {
            let rate = p.rate.smoothed.next();
            let depth = p.depth.smoothed.next() / 10.0;
            let manual = p.manual.smoothed.next();
            let regen = p.regen.smoothed.next() / 100.0;
            let mix = p.mix.smoothed.next() / 10.0;
            let width = p.width.smoothed.next() / 360.0;
            let wet_amt = mix * self.send.next();

            self.phase += rate / sr;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }

            let in_l = frame.get_mut(0).map_or(0.0, |s| *s);
            let in_r = if stereo_in { frame.get_mut(1).map_or(in_l, |s| *s) } else { in_l };
            let ins = [in_l, in_r];
            let mut outs = [0.0f32; 2];
            for i in 0..2 {
                let ph = (self.phase + width * i as f32).fract();
                let d_ms = manual + depth * 8.0 * sweep(ph);
                d_now[i] = d_ms;
                let wet = self.lines[i].read((d_ms * ms).max(1.0));
                self.fb_state[i] = self.dc[i].process(wet);
                let fb = shaper::soft_clip(self.fb_state[i] * regen * 1.1) / 1.1;
                self.lines[i].write(ins[i] + fb);
                // Equal-gain blend: at noon the notches go all the way down.
                outs[i] = ins[i] * (1.0 - wet_amt) + wet * wet_amt;
                // Regen adds level; tame it so high settings don't jump out of the mix.
                outs[i] *= 1.0 - 0.35 * regen.abs() * wet_amt;
            }
            peak = peak.max(outs[0].abs()).max(outs[1].abs());
            if channels >= 2 {
                if let Some(s) = frame.get_mut(0) {
                    *s = outs[0];
                }
                if let Some(s) = frame.get_mut(1) {
                    *s = outs[1];
                }
            } else if let Some(s) = frame.get_mut(0) {
                *s = outs[0];
            }
        }
        let m = &self.meters;
        m.delay_l.store(d_now[0], Ordering::Relaxed);
        m.delay_r.store(d_now[1], Ordering::Relaxed);
        m.level.store(peak.max(m.level.load(Ordering::Relaxed) * 0.9), Ordering::Relaxed);
        ProcessStatus::Normal
    }
}

impl ClapPlugin for Contrail {
    const CLAP_ID: &'static str = "com.powerg-rage.contrail";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Lush stereo flanger");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Flanger, ClapFeature::Mono, ClapFeature::Stereo];
}

impl Vst3Plugin for Contrail {
    const VST3_CLASS_ID: [u8; 16] = *b"PGRageContrail01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Modulation, Vst3SubCategory::Stereo];
}

nih_export_clap!(Contrail);
nih_export_vst3!(Contrail);

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48000.0;

    fn with(params: ContrailParams) -> Contrail {
        let p = Contrail { params: Arc::new(params), ..Default::default() };
        let ps = &p.params;
        for f in [&ps.rate, &ps.depth, &ps.manual, &ps.regen, &ps.mix, &ps.width] {
            rage_test::reset_smoother(f, SR);
        }
        p
    }

    #[test]
    fn processes_a_riff_cleanly_on_all_layouts() {
        let input = rage_test::guitar::chug_riff(SR);
        for channels in [1, 2] {
            let out = rage_test::render(&mut with(Default::default()), &input, channels, SR);
            rage_test::assert_sane(&out);
            for ch in &out {
                assert!(rage_test::peak(ch) < 0.8, "too hot: {}", rage_test::peak(ch));
                assert!(rage_test::rms(ch) > 0.02, "too quiet: {}", rage_test::rms(ch));
            }
        }
    }

    #[test]
    fn mix_at_noon_notches_the_first_comb_frequency() {
        // Freeze the sweep at MANUAL = 1 ms, no regen: the first notch sits at 500 Hz.
        let params = ContrailParams {
            depth: knob_0_10("Depth", 0.0),
            manual: FloatParam::new("Manual", 1.0, FloatRange::Linear { min: 0.1, max: 6.0 }),
            regen: FloatParam::new("Regen", 0.0, FloatRange::Linear { min: -95.0, max: 95.0 }),
            ..Default::default()
        };
        let tone = |f: f32| -> Vec<f32> {
            (0..24000).map(|n| (std::f32::consts::TAU * f * n as f32 / SR).sin() * 0.5).collect()
        };
        let notch = rage_test::render(&mut with(params), &tone(500.0), 1, SR);
        let params = ContrailParams {
            depth: knob_0_10("Depth", 0.0),
            manual: FloatParam::new("Manual", 1.0, FloatRange::Linear { min: 0.1, max: 6.0 }),
            regen: FloatParam::new("Regen", 0.0, FloatRange::Linear { min: -95.0, max: 95.0 }),
            ..Default::default()
        };
        let peak = rage_test::render(&mut with(params), &tone(1000.0), 1, SR);
        let n = rage_test::peak(&notch[0][12000..]);
        let p = rage_test::peak(&peak[0][12000..]);
        assert!(n < 0.05, "500 Hz should be notched, got {n}");
        assert!(p > 0.4, "1 kHz should pass, got {p}");
    }

    #[test]
    fn extreme_regen_stays_bounded() {
        for r in [-95.0, 95.0] {
            let params = ContrailParams {
                regen: FloatParam::new("Regen", r, FloatRange::Linear { min: -95.0, max: 95.0 }),
                mix: knob_0_10("Mix", 10.0),
                ..Default::default()
            };
            let out = rage_test::render(&mut with(params), &rage_test::guitar::chug_riff(SR), 2, SR);
            rage_test::assert_sane(&out);
        }
    }

    /// `RAGE_DEMO=1 cargo test -p contrail demo` writes target/demo/contrail.wav
    #[test]
    fn demo() {
        if std::env::var("RAGE_DEMO").is_err() {
            return;
        }
        let params = ContrailParams {
            rate: FloatParam::new("Rate", 0.35, FloatRange::Linear { min: 0.02, max: 8.0 }),
            regen: FloatParam::new("Regen", 70.0, FloatRange::Linear { min: -95.0, max: 95.0 }),
            ..Default::default()
        };
        let mut input = rage_test::guitar::jazz_chords(SR);
        input.extend(rage_test::guitar::chug_riff(SR));
        let out = rage_test::render(&mut with(params), &input, 2, SR);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/demo");
        rage_test::write_wav(&dir.join("contrail.wav"), &out, SR);
    }
}
