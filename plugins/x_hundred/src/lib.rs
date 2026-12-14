//! # PowerG X-Hundred
//!
//! A two-channel, 100 W, all-tube head model with every panel control working: Rhythm (bright,
//! volume), Lead (drive, gain switch, volume), active Bass/Mid/Treble/Presence, a 5-band
//! graphic EQ assignable to either channel, spring reverb, master with the FS-boost mode, the
//! footswitch functions (channel, reverb, boost/mute), standby, and the rear-panel power
//! (100/50/25 W), tube type (6L6/EL34) and speaker load (4/8/16 Ω) switches. Mono in, mono or
//! stereo out. As a combo it has a built-in IR cab, switched by the OPERATE / STANDBY toggle. The DSP lives in [`amp`].

use nih_plug::prelude::*;
use parking_lot::RwLock;
use rage_dsp::cab::{self, CabEngine, CabLoader};
use rage_dsp::NoiseGate;
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub mod amp;
mod editor;

use amp::{Amp, Controls, Load, Power, Tubes, GEQ_RANGE_DB};

/// Display name of the built-in IR.
pub const BUILT_IN_CAB: &str = "Built-in 2x12 Combo";

const CAB_DELAY: usize = rage_dsp::Convolver::BLOCK;
/// Output scaling with the IR on / off (line out). Tuned so a DI riff peaks well under 0.8.
const CAB_LEVEL: f32 = 0.7;
const LINE_LEVEL: f32 = 1.4;

/// Values the audio thread publishes for the UI.
#[derive(Default)]
pub struct Meters {
    pub input: AtomicF32,
    pub output: AtomicF32,
    /// Noise gate gain, 0 (closed) .. 1 (open).
    pub gate: AtomicF32,
}

#[derive(Enum, PartialEq, Eq, Clone, Copy, Debug)]
pub enum PowerSetting {
    #[id = "100w"]
    #[name = "100 W"]
    W100,
    #[id = "50w"]
    #[name = "50 W"]
    W50,
    #[id = "25w"]
    #[name = "25 W"]
    W25,
}

#[derive(Enum, PartialEq, Eq, Clone, Copy, Debug)]
pub enum TubeSetting {
    #[id = "6l6"]
    #[name = "6L6"]
    SixL6,
    #[id = "el34"]
    #[name = "EL34"]
    El34,
}

#[derive(Enum, PartialEq, Eq, Clone, Copy, Debug)]
pub enum LoadSetting {
    #[id = "4"]
    #[name = "4 Ω"]
    Ohm4,
    #[id = "8"]
    #[name = "8 Ω"]
    Ohm8,
    #[id = "16"]
    #[name = "16 Ω"]
    Ohm16,
}

#[derive(Params)]
pub struct XHundredParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<nih_plug_egui::EguiState>,
    #[persist = "ir-path"]
    pub ir_path: Arc<RwLock<String>>,

    // Front panel, in panel order.
    #[id = "bright"]
    pub bright: BoolParam,
    #[id = "rhy_vol"]
    pub rhythm_volume: FloatParam,
    #[id = "drive"]
    pub drive: FloatParam,
    /// The Lead channel's GAIN (hi gain) switch.
    #[id = "gain_sw"]
    pub gain_switch: BoolParam,
    #[id = "lead_vol"]
    pub lead_volume: FloatParam,
    /// Channel switch (also the footswitch's channel function): true = Lead.
    #[id = "channel"]
    pub lead: BoolParam,
    #[id = "master"]
    pub master: FloatParam,
    #[id = "fs_boost"]
    pub fs_boost: BoolParam,
    #[id = "bass"]
    pub bass: FloatParam,
    #[id = "mid"]
    pub mid: FloatParam,
    #[id = "treble"]
    pub treble: FloatParam,
    #[id = "presence"]
    pub presence: FloatParam,
    #[id = "reverb"]
    pub reverb: FloatParam,
    #[id = "geq1"]
    pub geq1: FloatParam,
    #[id = "geq2"]
    pub geq2: FloatParam,
    #[id = "geq3"]
    pub geq3: FloatParam,
    #[id = "geq4"]
    pub geq4: FloatParam,
    #[id = "geq5"]
    pub geq5: FloatParam,
    /// Graphic EQ in / out (was the hardware's Lead / Rhythm assign switch; the id is kept so
    /// saved projects load: the old "Lead" position is now "On").
    #[id = "eq_assign"]
    pub eq_on: BoolParam,

    // Footswitch functions (channel is shared with the front switch above).
    #[id = "fs_reverb"]
    pub reverb_on: BoolParam,
    #[id = "fs_boost_mute"]
    pub boost_mute: BoolParam,

    // Rear panel.
    #[id = "rms_power"]
    pub power: EnumParam<PowerSetting>,
    #[id = "bias"]
    pub tubes: EnumParam<TubeSetting>,
    #[id = "ohms"]
    pub load: EnumParam<LoadSetting>,

    /// Mains POWER switch.
    #[id = "mains"]
    pub mains: BoolParam,
    /// The OPERATE / STANDBY switch doubles as the cab IR switch: Operate = IR on, Standby = IR
    /// off (the flat line out).
    #[id = "cab"]
    pub cab: BoolParam,
    #[id = "output"]
    pub output: FloatParam,
    /// Not on the hardware: a noise gate keyed from the guitar input, so high gain is silent
    /// between notes. -96 dB = off.
    #[id = "gate"]
    pub gate: FloatParam,
}

fn knob(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 10.0 })
        .with_smoother(SmoothingStyle::Linear(40.0))
        .with_value_to_string(formatters::v2s_f32_rounded(1))
}

fn fader(name: &str) -> FloatParam {
    FloatParam::new(name, 0.0, FloatRange::Linear { min: -GEQ_RANGE_DB, max: GEQ_RANGE_DB })
        .with_smoother(SmoothingStyle::Linear(40.0))
        .with_unit(" dB")
        .with_value_to_string(Arc::new(|v| format!("{v:+.1}")))
}

fn named_bool(name: &str, default: bool, off: &'static str, on: &'static str) -> BoolParam {
    BoolParam::new(name, default).with_value_to_string(Arc::new(move |v| if v { on.into() } else { off.into() }))
}

impl Default for XHundredParams {
    fn default() -> Self {
        Self {
            editor_state: nih_plug_egui::EguiState::from_size(editor::WIDTH, editor::HEIGHT),
            ir_path: Arc::new(RwLock::new(String::new())),
            bright: named_bool("Bright", false, "Off", "On"),
            rhythm_volume: knob("Rhythm Volume", 5.0),
            drive: knob("Drive", 6.0),
            gain_switch: named_bool("Gain", false, "Off", "On"),
            lead_volume: knob("Lead Volume", 5.0),
            lead: named_bool("Channel", true, "Rhythm", "Lead"),
            master: knob("Master", 5.0),
            fs_boost: named_bool("FS Boost", false, "Master", "Boost"),
            bass: knob("Bass", 5.0),
            mid: knob("Mid", 5.0),
            treble: knob("Treble", 5.0),
            presence: knob("Presence", 5.0),
            reverb: knob("Reverb", 2.0),
            geq1: fader("EQ 80 Hz"),
            geq2: fader("EQ 240 Hz"),
            geq3: fader("EQ 750 Hz"),
            geq4: fader("EQ 2.2 kHz"),
            geq5: fader("EQ 5 kHz"),
            eq_on: named_bool("Graphic EQ", true, "Off", "On"),
            reverb_on: named_bool("FS Reverb", true, "Off", "On"),
            boost_mute: named_bool("FS Boost/Mute", false, "Off", "On"),
            power: EnumParam::new("RMS Power", PowerSetting::W100),
            tubes: EnumParam::new("Power Tube Bias", TubeSetting::SixL6),
            load: EnumParam::new("Speaker Ohms", LoadSetting::Ohm8),
            mains: named_bool("Power", true, "Off", "On"),
            cab: named_bool("Operate / Standby (Cab IR)", true, "Standby (IR off)", "Operate (IR on)"),
            output: FloatParam::new("Output", 0.0, FloatRange::Linear { min: -24.0, max: 12.0 })
                .with_smoother(SmoothingStyle::Linear(40.0))
                .with_unit(" dB")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            gate: FloatParam::new("Noise Gate", -66.0, FloatRange::Linear { min: -96.0, max: -30.0 })
                .with_unit(" dB")
                .with_value_to_string(Arc::new(|v| if v <= -96.0 { "Off".into() } else { format!("{v:.0}") })),
        }
    }
}

impl XHundredParams {
    pub fn geq(&self) -> [&FloatParam; 5] {
        [&self.geq1, &self.geq2, &self.geq3, &self.geq4, &self.geq5]
    }

    #[cfg(test)]
    fn float_params(&self) -> [&FloatParam; 15] {
        [
            &self.rhythm_volume,
            &self.drive,
            &self.lead_volume,
            &self.master,
            &self.bass,
            &self.mid,
            &self.treble,
            &self.presence,
            &self.reverb,
            &self.geq1,
            &self.geq2,
            &self.geq3,
            &self.geq4,
            &self.geq5,
            &self.output,
        ]
    }

    /// Current (unsmoothed) control values.
    pub fn controls(&self) -> Controls {
        Controls {
            lead: self.lead.value(),
            rhythm_volume: self.rhythm_volume.value(),
            bright: self.bright.value(),
            drive: self.drive.value(),
            hi_gain: self.gain_switch.value(),
            lead_volume: self.lead_volume.value(),
            bass: self.bass.value(),
            mid: self.mid.value(),
            treble: self.treble.value(),
            presence: self.presence.value(),
            reverb: self.reverb.value(),
            reverb_on: self.reverb_on.value(),
            geq: self.geq().map(|p| p.value()),
            eq_on: self.eq_on.value(),
            master: self.master.value(),
            fs_boost_mode: self.fs_boost.value(),
            boost_mute_pressed: self.boost_mute.value(),
            power_on: self.mains.value(),
            power: match self.power.value() {
                PowerSetting::W100 => Power::W100,
                PowerSetting::W50 => Power::W50,
                PowerSetting::W25 => Power::W25,
            },
            tubes: match self.tubes.value() {
                TubeSetting::SixL6 => Tubes::SixL6,
                TubeSetting::El34 => Tubes::El34,
            },
            load: match self.load.value() {
                LoadSetting::Ohm4 => Load::Ohm4,
                LoadSetting::Ohm8 => Load::Ohm8,
                LoadSetting::Ohm16 => Load::Ohm16,
            },
        }
    }
}

pub struct XHundred {
    params: Arc<XHundredParams>,
    sample_rate: f32,
    input_channels: usize,
    amp: Amp,
    cab: CabEngine,
    cab_loader: Arc<CabLoader>,
    cab_bypass_delay: [f32; CAB_DELAY],
    cab_bypass_pos: usize,
    gate: NoiseGate,
    meters: Arc<Meters>,
}

impl Default for XHundred {
    fn default() -> Self {
        let (cab, cab_loader) = cab::new_with_default(48000.0, rage_dsp::ir::default_cab_combo_2x12, BUILT_IN_CAB);
        Self {
            params: Arc::new(XHundredParams::default()),
            sample_rate: 48000.0,
            input_channels: 1,
            amp: Amp::new(48000.0),
            cab,
            cab_loader,
            cab_bypass_delay: [0.0; CAB_DELAY],
            cab_bypass_pos: 0,
            gate: NoiseGate::new(48000.0),
            meters: Arc::new(Meters::default()),
        }
    }
}

impl Plugin for XHundred {
    const NAME: &'static str = "PowerG X-Hundred";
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
        self.amp = Amp::new(self.sample_rate);
        self.amp.settle(&self.params.controls());
        self.gate.set_sample_rate(self.sample_rate);
        self.cab_loader.set_path(&self.params.ir_path.read());
        self.cab.rebuild(&self.cab_loader, self.sample_rate);
        context.set_latency_samples(self.amp.latency() + self.cab.latency());
        true
    }

    fn reset(&mut self) {
        self.amp.reset();
        self.amp.settle(&self.params.controls());
        self.cab.reset();
        self.gate.reset();
        self.cab_bypass_delay = [0.0; CAB_DELAY];
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        self.cab.poll();
        let cab_on = self.params.cab.value();
        let stereo_in = self.input_channels >= 2;
        let mut c = self.params.controls();
        self.gate.set_threshold_db(self.params.gate.value());
        let mut in_peak = 0.0f32;
        let mut out_peak = 0.0f32;

        for mut frame in buffer.iter_samples() {
            let p = &self.params;
            c.rhythm_volume = p.rhythm_volume.smoothed.next();
            c.drive = p.drive.smoothed.next();
            c.lead_volume = p.lead_volume.smoothed.next();
            c.master = p.master.smoothed.next();
            c.bass = p.bass.smoothed.next();
            c.mid = p.mid.smoothed.next();
            c.treble = p.treble.smoothed.next();
            c.presence = p.presence.smoothed.next();
            c.reverb = p.reverb.smoothed.next();
            for (g, f) in c.geq.iter_mut().zip(p.geq()) {
                *g = f.smoothed.next();
            }
            let output = rage_dsp::db_to_gain(p.output.smoothed.next());

            let left = frame.get_mut(0).map_or(0.0, |s| *s);
            let x = if stereo_in { 0.5 * (left + frame.get_mut(1).map_or(left, |s| *s)) } else { left };
            in_peak = in_peak.max(x.abs());

            // Gate keyed from the clean input, applied after the preamp gain (pre-cab).
            let amp_out = self.amp.process(x, &c);
            let amp_out = self.gate.process(x, amp_out);

            let cabbed = self.cab.process(amp_out);
            let delayed = self.cab_bypass_delay[self.cab_bypass_pos];
            self.cab_bypass_delay[self.cab_bypass_pos] = amp_out;
            self.cab_bypass_pos = (self.cab_bypass_pos + 1) % CAB_DELAY;
            // Cab off = the balanced line out (taken from the speaker jack, no speaker colour).
            let y = if cab_on { cabbed * CAB_LEVEL } else { delayed * LINE_LEVEL } * output;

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

impl ClapPlugin for XHundred {
    const CLAP_ID: &'static str = "com.powerg-rage.x-hundred";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Two-channel 100 W tube head with graphic EQ, reverb and IR cab loader");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Distortion, ClapFeature::Mono, ClapFeature::Stereo];
}

impl Vst3Plugin for XHundred {
    const VST3_CLASS_ID: [u8; 16] = *b"PGRageXHundred01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Distortion, Vst3SubCategory::Mono];
}

nih_export_clap!(XHundred);
nih_export_vst3!(XHundred);

#[cfg(test)]
mod tests;
