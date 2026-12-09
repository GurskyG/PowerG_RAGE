//! # PowerG Velvet Lounge
//!
//! An original warm clean amp for jazz, neo-soul and smooth cleans. Mono in, mono or stereo out.
//!
//! ```text
//! in -> BRIGHT shelf (fades out as VOLUME rises) -> VOLUME -> [2x oversampled gentle triode]
//!    -> BASS / MIDDLE / TREBLE -> WARMTH (darkening + soft power-tube squash) -> MASTER
//!    -> CAB (warm open-back built-in or your IR) -> OUTPUT
//! ```

use nih_plug::prelude::*;
use parking_lot::RwLock;
use rage_dsp::cab::{self, CabEngine, CabLoader};
use rage_dsp::{shaper, Biquad, DcBlocker, OnePole, Oversampler};
use std::sync::atomic::Ordering;
use std::sync::Arc;

mod editor;

const CAB_DELAY: usize = rage_dsp::Convolver::BLOCK;
pub const BUILT_IN_CAB: &str = "Built-in Velvet 2x12";

#[derive(Default)]
pub struct Meters {
    pub input: AtomicF32,
    pub output: AtomicF32,
}

pub struct VelvetLounge {
    params: Arc<VelvetLoungeParams>,
    sample_rate: f32,
    input_channels: usize,
    input_hp: Biquad,
    bright: Biquad,
    pre_os: Oversampler,
    pre_lp: OnePole,
    dc: DcBlocker,
    bass: Biquad,
    mid: Biquad,
    treble: Biquad,
    warmth_lp: OnePole,
    power_dc: DcBlocker,
    cab: CabEngine,
    cab_loader: Arc<CabLoader>,
    cab_bypass_delay: [f32; CAB_DELAY],
    cab_bypass_pos: usize,
    meters: Arc<Meters>,
    filter_countdown: u32,
}

#[derive(Params)]
pub struct VelvetLoungeParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<nih_plug_egui::EguiState>,
    #[persist = "ir-path"]
    pub ir_path: Arc<RwLock<String>>,

    #[id = "volume"]
    pub volume: FloatParam,
    #[id = "bright"]
    pub bright: BoolParam,
    #[id = "bass"]
    pub bass: FloatParam,
    #[id = "mid"]
    pub mid: FloatParam,
    #[id = "treble"]
    pub treble: FloatParam,
    #[id = "warmth"]
    pub warmth: FloatParam,
    #[id = "master"]
    pub master: FloatParam,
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

impl Default for VelvetLoungeParams {
    fn default() -> Self {
        Self {
            editor_state: nih_plug_egui::EguiState::from_size(editor::WIDTH, editor::HEIGHT),
            ir_path: Arc::new(RwLock::new(String::new())),
            volume: knob_0_10("Volume", 4.0),
            bright: BoolParam::new("Bright", false),
            bass: knob_0_10("Bass", 6.0),
            mid: knob_0_10("Middle", 5.0),
            treble: knob_0_10("Treble", 4.0),
            warmth: knob_0_10("Warmth", 5.0),
            master: knob_0_10("Master", 5.0),
            cab: BoolParam::new("Cab", true),
            output: FloatParam::new("Output", 0.0, FloatRange::Linear { min: -24.0, max: 12.0 })
                .with_smoother(SmoothingStyle::Linear(40.0))
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
        }
    }
}

impl Default for VelvetLounge {
    fn default() -> Self {
        let (cab, cab_loader) = cab::new_with_default(48000.0, rage_dsp::ir::default_cab_warm, BUILT_IN_CAB);
        Self {
            params: Arc::new(VelvetLoungeParams::default()),
            sample_rate: 48000.0,
            input_channels: 1,
            input_hp: Biquad::default(),
            bright: Biquad::default(),
            pre_os: Oversampler::new(2, 16),
            pre_lp: OnePole::default(),
            dc: DcBlocker::default(),
            bass: Biquad::default(),
            mid: Biquad::default(),
            treble: Biquad::default(),
            warmth_lp: OnePole::default(),
            power_dc: DcBlocker::default(),
            cab,
            cab_loader,
            cab_bypass_delay: [0.0; CAB_DELAY],
            cab_bypass_pos: 0,
            meters: Arc::new(Meters::default()),
            filter_countdown: 0,
        }
    }
}

fn knob_db(v: f32, range: f32) -> f32 {
    (v / 5.0 - 1.0) * range
}

impl VelvetLounge {
    fn update_filters(&mut self, volume: f32, bass: f32, mid: f32, treble: f32, warmth: f32, bright: bool) {
        let sr = self.sample_rate;
        // Like a bright cap across a volume pot: strong at low volume, gone when cranked.
        let bright_db = if bright { 7.0 * (1.0 - volume / 10.0) } else { 0.0 };
        self.bright.set_high_shelf(2200.0, 0.7, bright_db, sr);
        self.bass.set_low_shelf(100.0, 0.7, knob_db(bass, 12.0), sr);
        self.mid.set_peaking(550.0, 0.55, knob_db(mid, 8.0), sr);
        self.treble.set_high_shelf(3200.0, 0.7, knob_db(treble, 12.0), sr);
        // Warmth rolls the top end from 12 kHz down to 3.5 kHz.
        self.warmth_lp.set_cutoff(12000.0 * (3500.0f32 / 12000.0).powf(warmth / 10.0), sr);
    }

    fn latency(&self) -> u32 {
        self.pre_os.latency() + self.cab.latency()
    }
}

impl Plugin for VelvetLounge {
    const NAME: &'static str = "PowerG Velvet Lounge";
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
        self.input_hp.set_highpass(45.0, 0.7, sr);
        self.pre_lp.set_cutoff(9000.0, sr * 2.0);
        self.dc.set_sample_rate(sr);
        self.power_dc.set_sample_rate(sr);
        self.cab_loader.set_path(&self.params.ir_path.read());
        self.cab.rebuild(&self.cab_loader, sr);
        let p = &self.params;
        let v = (p.volume.value(), p.bass.value(), p.mid.value(), p.treble.value(), p.warmth.value());
        self.update_filters(v.0, v.1, v.2, v.3, v.4, p.bright.value());
        context.set_latency_samples(self.latency());
        true
    }

    fn reset(&mut self) {
        for f in [&mut self.input_hp, &mut self.bright, &mut self.bass, &mut self.mid, &mut self.treble] {
            f.reset();
        }
        self.pre_os.reset();
        self.pre_lp.reset();
        self.warmth_lp.reset();
        self.dc.reset();
        self.power_dc.reset();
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
        let bright = self.params.bright.value();
        let stereo_in = self.input_channels >= 2;
        let (mut in_peak, mut out_peak) = (0.0f32, 0.0f32);

        for mut frame in buffer.iter_samples() {
            let p = &self.params;
            let volume = p.volume.smoothed.next();
            let (bass, mid, treble) = (p.bass.smoothed.next(), p.mid.smoothed.next(), p.treble.smoothed.next());
            let warmth = p.warmth.smoothed.next();
            let master = p.master.smoothed.next();
            let output = rage_dsp::db_to_gain(p.output.smoothed.next());

            if self.filter_countdown == 0 {
                self.update_filters(volume, bass, mid, treble, warmth, bright);
                self.filter_countdown = 16;
            }
            self.filter_countdown -= 1;

            let left = frame.get_mut(0).map_or(0.0, |s| *s);
            let x = if stereo_in { 0.5 * (left + frame.get_mut(1).map_or(left, |s| *s)) } else { left };
            in_peak = in_peak.max(x.abs());

            // Preamp: very gentle; at high VOLUME it starts to sag and round off.
            let drive = rage_dsp::db_to_gain(volume * 2.4); // 0..+24 dB
            let pre = self.bright.process(self.input_hp.process(x)) * drive;
            let lp = &mut self.pre_lp;
            let shaped = self.pre_os.process(pre, |s| lp.lowpass(shaper::triode(s * 1.2, 0.08)));
            let pre_out = self.dc.process(shaped);

            let toned = self.treble.process(self.mid.process(self.bass.process(pre_out)));

            // Power section: WARMTH darkens and pushes the (soft) power tubes a little harder.
            let push = rage_dsp::db_to_gain(-6.0 + warmth * 0.9);
            let master_gain = rage_dsp::db_to_gain(-18.0 + master * 2.4);
            let warm = self.warmth_lp.lowpass(toned * master_gain * push);
            let powered = self.power_dc.process(shaper::soft_clip(warm) / push.max(1.0));

            let cabbed = self.cab.process(powered);
            let delayed = self.cab_bypass_delay[self.cab_bypass_pos];
            self.cab_bypass_delay[self.cab_bypass_pos] = powered;
            self.cab_bypass_pos = (self.cab_bypass_pos + 1) % CAB_DELAY;
            let y = if cab_on { cabbed * 0.5 } else { delayed * 0.5 } * output;

            out_peak = out_peak.max(y.abs());
            for s in frame.iter_mut() {
                *s = y;
            }
        }

        let m = &self.meters;
        let decay = |a: &AtomicF32, v: f32| a.store(v.max(a.load(Ordering::Relaxed) * 0.9), Ordering::Relaxed);
        decay(&m.input, in_peak);
        decay(&m.output, out_peak);
        ProcessStatus::Normal
    }
}

impl ClapPlugin for VelvetLounge {
    const CLAP_ID: &'static str = "com.powerg-rage.velvet-lounge";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Warm clean amp for jazz, with IR cab loader");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Distortion, ClapFeature::Mono, ClapFeature::Stereo];
}

impl Vst3Plugin for VelvetLounge {
    const VST3_CLASS_ID: [u8; 16] = *b"PGRageVelvetLnge";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Distortion, Vst3SubCategory::Mono];
}

nih_export_clap!(VelvetLounge);
nih_export_vst3!(VelvetLounge);

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48000.0;

    fn plugin() -> VelvetLounge {
        let p = VelvetLounge::default();
        let ps = &p.params;
        for f in [&ps.volume, &ps.bass, &ps.mid, &ps.treble, &ps.warmth, &ps.master, &ps.output] {
            rage_test::reset_smoother(f, SR);
        }
        p
    }

    #[test]
    fn processes_a_riff_cleanly_on_all_layouts() {
        let input = rage_test::guitar::chug_riff(SR);
        for channels in [1, 2] {
            let out = rage_test::render(&mut plugin(), &input, channels, SR);
            rage_test::assert_sane(&out);
            let (peak, rms) = (rage_test::peak(&out[0]), rage_test::rms(&out[0]));
            assert!(rms > 0.02 && peak < 0.8, "peak {peak} rms {rms}");
        }
    }

    #[test]
    fn stays_mostly_clean_at_default_settings() {
        // A clean amp should keep the dynamics: the ringing chord at the end must decay.
        let input = rage_test::guitar::chug_riff(SR);
        let out = rage_test::render(&mut plugin(), &input, 1, SR);
        let n = out[0].len();
        let early = rage_test::rms(&out[0][(2.6 * SR) as usize..(3.0 * SR) as usize]);
        let late = rage_test::rms(&out[0][n - (0.4 * SR) as usize..]);
        assert!(late < early * 0.7, "no decay: early {early} late {late}");
    }

    /// `RAGE_DEMO=1 cargo test -p velvet_lounge demo` writes target/demo/velvet_lounge.wav
    #[test]
    fn demo() {
        if std::env::var("RAGE_DEMO").is_err() {
            return;
        }
        let input = rage_test::guitar::jazz_chords(SR);
        let out = rage_test::render(&mut plugin(), &input, 1, SR);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/demo");
        rage_test::write_wav(&dir.join("di_jazz.wav"), &[input], SR);
        rage_test::write_wav(&dir.join("velvet_lounge.wav"), &out, SR);
    }
}
