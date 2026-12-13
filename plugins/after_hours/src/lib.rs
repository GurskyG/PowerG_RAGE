//! # PowerG After Hours
//!
//! A lush stereo reverb for clean tones: pre-delay, an 8-line modulated feedback delay network
//! (from `rage_dsp::reverb`), damping, a low cut on the tail, and a dry/wet mix. Mono in gives a
//! wide stereo tail.
//!
//! ```text
//! in ──┬────────────────────────────────────────────> dry ──┐
//!      └> PRE-DELAY ─> FDN (SIZE, DECAY, TONE) ─> low cut ─> wet ─┴> MIX -> out
//! ```

use nih_plug::prelude::*;
use rage_dsp::{DelayLine, Fdn, OnePole};
use std::sync::atomic::Ordering;
use std::sync::Arc;

mod editor;

pub const MAX_PREDELAY_MS: f32 = 200.0;

pub struct AfterHours {
    params: Arc<AfterHoursParams>,
    sample_rate: f32,
    fdn: Option<Fdn>,
    predelay: [Option<DelayLine>; 2],
    low_cut: [OnePole; 2],
    send: Smoother<f32>,
    countdown: u32,
    mono_in: bool,
    pub(crate) tail_level: Arc<AtomicF32>,
}

#[derive(Params)]
pub struct AfterHoursParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<nih_plug_egui::EguiState>,
    #[id = "decay"]
    pub decay: FloatParam,
    #[id = "size"]
    pub size: FloatParam,
    #[id = "tone"]
    pub tone: FloatParam,
    #[id = "predelay"]
    pub predelay: FloatParam,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "bypass"]
    pub bypass: BoolParam,
}

fn knob_0_10(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 10.0 })
        .with_smoother(SmoothingStyle::Linear(50.0))
        .with_value_to_string(formatters::v2s_f32_rounded(1))
}

impl Default for AfterHoursParams {
    fn default() -> Self {
        Self {
            editor_state: nih_plug_egui::EguiState::from_size(editor::WIDTH, editor::HEIGHT),
            decay: FloatParam::new(
                "Decay",
                2.8,
                FloatRange::Skewed { min: 0.3, max: 12.0, factor: FloatRange::skew_factor(-1.5) },
            )
            .with_unit(" s")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            size: knob_0_10("Size", 6.0),
            tone: knob_0_10("Tone", 4.5),
            predelay: FloatParam::new("Pre-delay", 25.0, FloatRange::Linear { min: 0.0, max: MAX_PREDELAY_MS })
                .with_smoother(SmoothingStyle::Linear(80.0))
                .with_unit(" ms")
                .with_value_to_string(formatters::v2s_f32_rounded(0)),
            mix: knob_0_10("Mix", 3.5),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
        }
    }
}

impl Default for AfterHours {
    fn default() -> Self {
        Self {
            params: Arc::new(AfterHoursParams::default()),
            sample_rate: 48000.0,
            fdn: None,
            predelay: [None, None],
            low_cut: [OnePole::default(); 2],
            send: Smoother::new(SmoothingStyle::Linear(15.0)),
            countdown: 0,
            mono_in: false,
            tail_level: Arc::new(AtomicF32::new(0.0)),
        }
    }
}

impl AfterHours {
    fn update_tank(&mut self, size: f32, tone: f32) {
        let damping = 1800.0 * (11000.0f32 / 1800.0).powf(tone / 10.0);
        if let Some(f) = self.fdn.as_mut() {
            f.set_params(0.45 + size / 10.0 * 1.1, self.params.decay.value(), damping);
        }
    }
}

impl Plugin for AfterHours {
    const NAME: &'static str = "PowerG After Hours";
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
        editor::create(self.params.clone(), self.tail_level.clone())
    }

    fn initialize(&mut self, layout: &AudioIOLayout, config: &BufferConfig, _ctx: &mut impl InitContext<Self>) -> bool {
        let sr = config.sample_rate;
        self.sample_rate = sr;
        self.mono_in = layout.main_input_channels.map_or(1, |c| c.get()) == 1;
        self.fdn = Some(Fdn::new(sr));
        let pd = (MAX_PREDELAY_MS * 0.001 * sr) as usize + 8;
        self.predelay = [Some(DelayLine::new(pd)), Some(DelayLine::new(pd))];
        for lc in self.low_cut.iter_mut() {
            lc.set_cutoff(140.0, sr);
        }
        self.update_tank(self.params.size.value(), self.params.tone.value());
        true
    }

    fn reset(&mut self) {
        if let Some(f) = self.fdn.as_mut() {
            f.reset();
        }
        for d in self.predelay.iter_mut().flatten() {
            d.reset();
        }
        self.low_cut.iter_mut().for_each(OnePole::reset);
        self.send.reset(if self.params.bypass.value() { 0.0 } else { 1.0 });
        self.countdown = 0;
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let sr = self.sample_rate;
        self.send.set_target(sr, if self.params.bypass.value() { 0.0 } else { 1.0 });
        let mut tail_peak = 0.0f32;

        for mut frame in buffer.iter_samples() {
            let size = self.params.size.smoothed.next();
            let tone = self.params.tone.smoothed.next();
            let mix = self.params.mix.smoothed.next() / 10.0;
            let pre_ms = self.params.predelay.smoothed.next();
            let send = self.send.next();
            if self.countdown == 0 {
                self.update_tank(size, tone);
                self.countdown = 64;
            }
            self.countdown -= 1;

            let n = frame.len();
            let l = frame.get_mut(0).map_or(0.0, |s| *s);
            let r = if n >= 2 && !self.mono_in { frame.get_mut(1).map_or(l, |s| *s) } else { l };

            let pre = (pre_ms * 0.001 * sr).max(1.0);
            let [Some(pl), Some(pr)] = &mut self.predelay else { break };
            let dl = pl.read(pre);
            let dr = pr.read(pre);
            pl.write(l * send);
            pr.write(r * send);

            let Some(fdn) = self.fdn.as_mut() else { break };
            let (wl, wr) = fdn.process(dl, dr);
            let wl = self.low_cut[0].highpass(wl);
            let wr = self.low_cut[1].highpass(wr);
            tail_peak = tail_peak.max(wl.abs()).max(wr.abs());

            // Equal-ish power blend; the dry drops a little as the mix rises.
            let dry_gain = 1.0 - 0.5 * mix * mix;
            if n >= 2 {
                if let Some(s) = frame.get_mut(0) {
                    *s = l * dry_gain + wl * mix;
                }
                if let Some(s) = frame.get_mut(1) {
                    *s = r * dry_gain + wr * mix;
                }
            } else if let Some(s) = frame.get_mut(0) {
                *s = l * dry_gain + 0.5 * (wl + wr) * mix;
            }
        }
        let prev = self.tail_level.load(Ordering::Relaxed);
        self.tail_level.store(tail_peak.max(prev * 0.92), Ordering::Relaxed);
        ProcessStatus::Normal
    }
}

impl ClapPlugin for AfterHours {
    const CLAP_ID: &'static str = "com.powerg-rage.after-hours";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Lush late-night stereo reverb");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Reverb, ClapFeature::Mono, ClapFeature::Stereo];
}

impl Vst3Plugin for AfterHours {
    const VST3_CLASS_ID: [u8; 16] = *b"PGRageAfterHours";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Reverb];
}

nih_export_clap!(AfterHours);
nih_export_vst3!(AfterHours);

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48000.0;

    fn plugin() -> AfterHours {
        let p = AfterHours::default();
        for f in [&p.params.size, &p.params.tone, &p.params.mix, &p.params.predelay] {
            rage_test::reset_smoother(f, SR);
        }
        p
    }

    #[test]
    fn processes_chords_on_all_layouts() {
        let input = rage_test::guitar::jazz_chords(SR);
        for channels in [1, 2] {
            let out = rage_test::render(&mut plugin(), &input, channels, SR);
            rage_test::assert_sane(&out);
            assert!(rage_test::peak(&out[0]) < 0.8, "peak {}", rage_test::peak(&out[0]));
        }
    }

    #[test]
    fn mono_in_gives_wide_stereo_tail() {
        let mut impulse = vec![0.0; 96000];
        impulse[0] = 0.5;
        let out = rage_test::render(&mut plugin(), &impulse, 2, SR);
        let (l, r) = (&out[0][4800..], &out[1][4800..]);
        let diff: f32 = l.iter().zip(r).map(|(a, b)| (a - b).abs()).sum();
        assert!(diff > 1.0, "tail is mono");
        assert!(rage_test::rms(l) > 1e-4, "no tail");
    }

    /// `RAGE_DEMO=1 cargo test -p after_hours demo` writes target/demo/after_hours.wav
    #[test]
    fn demo() {
        if std::env::var("RAGE_DEMO").is_err() {
            return;
        }
        let mut input = rage_test::guitar::jazz_chords(SR);
        input.extend(std::iter::repeat_n(0.0, (3.0 * SR) as usize));
        let out = rage_test::render(&mut plugin(), &input, 2, SR);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/demo");
        rage_test::write_wav(&dir.join("after_hours.wav"), &out, SR);
    }
}
