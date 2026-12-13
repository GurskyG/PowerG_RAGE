//! The X-Hundred signal path, free of plugin-framework types so it can be unit tested and
//! re-voiced against the schematic without touching the parameter plumbing.
//!
//! ```text
//!            ┌─> BRIGHT ─> RHYTHM VOL ─> V1b ────────────────────────────┐ (crossfade on
//! in ─> V1a ─┤                                                           ├─  channel switch)
//!            └─> DRIVE ─> V2a ─> (GAIN switch: V2b) ─> V3a ─> LEAD VOL ──┘
//!   ─> BASS / MID / TREBLE (active) ─> 5-band GRAPHIC EQ (on the assigned channel only)
//!   ─> + spring REVERB (send cut by the footswitch, tail rings out)
//!   ─> MASTER  or  FS BOOST mode (master bypassed, knob = 0..+9 dB footswitch boost)
//!   ─> power amp: 4 x 6L6 / EL34, 100 / 50 / 25 W, supply sag, speaker load 4 / 8 / 16 Ω
//!   ─> PRESENCE (5-10 kHz) ─> STANDBY mute
//! ```
//!
//! Status: the topology and controls follow the published owner's manual. Component-derived
//! filter corners and stage gains get replaced with values from the schematic once it is in the
//! repo; every number that is still an estimate is marked `VOICING:` below.

use rage_dsp::{shaper, Biquad, DcBlocker, Fdn, OnePole, Oversampler};

/// Graphic EQ centre frequencies. VOICING: confirm against the panel legend / schematic.
pub const GEQ_FREQS: [f32; 5] = [80.0, 240.0, 750.0, 2200.0, 6600.0];
/// Graphic EQ range per band, from the manual ("up to 18 dB of boost or cut").
pub const GEQ_RANGE_DB: f32 = 18.0;
/// Maximum FS BOOST lift, from the manual ("up to 9 dB").
pub const BOOST_MAX_DB: f32 = 9.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    W100,
    W50,
    W25,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tubes {
    SixL6,
    El34,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load {
    Ohm4,
    Ohm8,
    Ohm16,
}

/// Every front- and rear-panel control, as plain values (knobs 0..10, EQ faders in dB).
#[derive(Clone, Copy, Debug)]
pub struct Controls {
    pub lead: bool,
    pub rhythm_volume: f32,
    pub bright: bool,
    pub drive: f32,
    pub gain_switch: bool,
    pub lead_volume: f32,
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
    pub presence: f32,
    pub reverb: f32,
    pub reverb_on: bool,
    pub geq: [f32; 5],
    /// true = graphic EQ on the Lead channel, false = on Rhythm.
    pub eq_on_lead: bool,
    pub master: f32,
    /// Rear/front FS BOOST switch: master bypassed, master knob sets the footswitch boost.
    pub fs_boost_mode: bool,
    /// The boost/mute footswitch: mutes in normal mode, boosts in FS BOOST mode.
    pub boost_mute_pressed: bool,
    pub standby: bool,
    pub power: Power,
    pub tubes: Tubes,
    pub load: Load,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            lead: true,
            rhythm_volume: 5.0,
            bright: false,
            drive: 6.0,
            gain_switch: false,
            lead_volume: 5.0,
            bass: 5.0,
            mid: 5.0,
            treble: 5.0,
            presence: 5.0,
            reverb: 2.0,
            reverb_on: true,
            geq: [0.0; 5],
            eq_on_lead: true,
            master: 5.0,
            fs_boost_mode: false,
            boost_mute_pressed: false,
            standby: false,
            power: Power::W100,
            tubes: Tubes::SixL6,
            load: Load::Ohm8,
        }
    }
}

/// Audio-taper pot (log, ~10% at mid travel would be too steep for a plugin; this is the usual
/// "A" curve approximation): 0..10 -> 0..1.
#[inline]
pub fn audio_taper(v: f32) -> f32 {
    let t = (v / 10.0).clamp(0.0, 1.0);
    t * t * (0.35 + 0.65 * t)
}

/// Knob 0..10 to a symmetric boost/cut in dB (5 = flat), like the manual's "start at 5".
#[inline]
fn knob_db(v: f32, range: f32) -> f32 {
    (v / 5.0 - 1.0) * range
}

/// One-pole smoother for switch crossfades (clicks are not part of the original).
#[derive(Clone, Copy, Default)]
struct Ramp {
    value: f32,
    coef: f32,
}

impl Ramp {
    fn set_time(&mut self, ms: f32, sr: f32) {
        self.coef = (-1.0 / (ms * 0.001 * sr)).exp();
    }
    #[inline]
    fn next(&mut self, target: f32) -> f32 {
        self.value = target + (self.value - target) * self.coef;
        self.value
    }
}

/// The active Bass / Mid / Treble filters for `c` (5 = flat). Also drawn by the editor.
/// VOICING: corners and range from the schematic.
pub fn tone_filters(c: &Controls, sr: f32) -> [Biquad; 3] {
    let mut f = [Biquad::default(); 3];
    f[0].set_low_shelf(110.0, 0.7, knob_db(c.bass, 14.0), sr);
    f[1].set_peaking(650.0, 0.7, knob_db(c.mid, 12.0), sr);
    f[2].set_high_shelf(2800.0, 0.7, knob_db(c.treble, 14.0), sr);
    f
}

/// The graphic EQ bands for `c`. Also drawn by the editor.
pub fn geq_filters(c: &Controls, sr: f32) -> [Biquad; 5] {
    let mut f = [Biquad::default(); 5];
    for (b, (&hz, &db)) in f.iter_mut().zip(GEQ_FREQS.iter().zip(c.geq.iter())) {
        b.set_peaking(hz, 1.4, db.clamp(-GEQ_RANGE_DB, GEQ_RANGE_DB), sr);
    }
    f
}

pub struct Amp {
    sr: f32,

    // Preamp (filters at 1x around the oversampled core).
    input_hp: Biquad,
    bright: Biquad,
    lead_tight: Biquad,
    os: Oversampler,
    lead_os: Oversampler,
    v1a_lead_lp: OnePole,
    v1a_lp: OnePole,
    v1b_lp: OnePole,
    v2a_lp: OnePole,
    v2b_lp: OnePole,
    v3a_lp: OnePole,
    pre_dc: DcBlocker,
    ch_ramp: Ramp,

    // Tone section.
    bass: Biquad,
    mid: Biquad,
    treble: Biquad,
    geq: [Biquad; 5],

    // Reverb (spring-voiced FDN).
    rev_hp: Biquad,
    rev_lp: Biquad,
    reverb: Fdn,
    rev_send: Ramp,

    // Master / boost / mute / standby.
    master_ramp: Ramp,
    standby_ramp: Ramp,

    // Power amp.
    power_os: Oversampler,
    el34_mid: Biquad,
    load_low: Biquad,
    load_high: Biquad,
    xfmr_hp: Biquad,
    xfmr_lp: OnePole,
    presence: Biquad,
    power_dc: DcBlocker,
    sag_env: f32,
    sag_att: f32,
    sag_rel: f32,

    countdown: u32,
}

impl Amp {
    /// Allocates; call off the audio thread.
    pub fn new(sr: f32) -> Self {
        let mut a = Self {
            sr,
            input_hp: Biquad::default(),
            bright: Biquad::default(),
            lead_tight: Biquad::default(),
            os: Oversampler::new(4, 16),
            lead_os: Oversampler::new(4, 16),
            v1a_lead_lp: OnePole::default(),
            v1a_lp: OnePole::default(),
            v1b_lp: OnePole::default(),
            v2a_lp: OnePole::default(),
            v2b_lp: OnePole::default(),
            v3a_lp: OnePole::default(),
            pre_dc: DcBlocker::default(),
            ch_ramp: Ramp::default(),
            bass: Biquad::default(),
            mid: Biquad::default(),
            treble: Biquad::default(),
            geq: [Biquad::default(); 5],
            rev_hp: Biquad::default(),
            rev_lp: Biquad::default(),
            reverb: Fdn::new(sr),
            rev_send: Ramp::default(),
            master_ramp: Ramp::default(),
            standby_ramp: Ramp::default(),
            power_os: Oversampler::new(2, 16),
            el34_mid: Biquad::default(),
            load_low: Biquad::default(),
            load_high: Biquad::default(),
            xfmr_hp: Biquad::default(),
            xfmr_lp: OnePole::default(),
            presence: Biquad::default(),
            power_dc: DcBlocker::default(),
            sag_env: 0.0,
            sag_att: 0.0,
            sag_rel: 0.0,
            countdown: 0,
        };
        a.set_sample_rate(sr);
        a
    }

    pub fn latency(&self) -> u32 {
        self.os.latency() + self.power_os.latency()
    }

    fn set_sample_rate(&mut self, sr: f32) {
        self.sr = sr;
        let os = sr * 4.0;
        // VOICING: coupling caps / cathode bypass corners, to come from the schematic.
        self.input_hp.set_highpass(35.0, 0.6, sr);
        self.lead_tight.set_highpass(140.0, 0.6, sr);
        self.v1a_lp.set_cutoff(14000.0, os);
        self.v1a_lead_lp.set_cutoff(14000.0, os);
        self.v1b_lp.set_cutoff(11000.0, os);
        self.v2a_lp.set_cutoff(9000.0, os);
        self.v2b_lp.set_cutoff(7000.0, os);
        self.v3a_lp.set_cutoff(6000.0, os);
        self.pre_dc.set_sample_rate(sr);
        self.power_dc.set_sample_rate(sr);
        self.ch_ramp.set_time(8.0, sr);
        self.rev_send.set_time(15.0, sr);
        self.master_ramp.set_time(10.0, sr);
        self.standby_ramp.set_time(40.0, sr);
        // Spring tank: band-limited send, short bright splash, ~2 s tail.
        self.rev_hp.set_highpass(380.0, 0.7, sr);
        self.rev_lp.set_lowpass(4200.0, 0.7, sr);
        self.reverb.set_params(0.55, 2.2, 3800.0);
        self.xfmr_hp.set_highpass(48.0, 0.65, sr);
        self.xfmr_lp.set_cutoff(9500.0, sr);
        self.el34_mid.set_peaking(1400.0, 0.8, 2.5, sr);
        self.sag_att = (-1.0 / (0.006 * sr)).exp();
        self.sag_rel = (-1.0 / (0.140 * sr)).exp();
    }

    pub fn reset(&mut self) {
        for f in [
            &mut self.input_hp,
            &mut self.bright,
            &mut self.lead_tight,
            &mut self.bass,
            &mut self.mid,
            &mut self.treble,
            &mut self.rev_hp,
            &mut self.rev_lp,
            &mut self.el34_mid,
            &mut self.load_low,
            &mut self.load_high,
            &mut self.xfmr_hp,
            &mut self.presence,
        ] {
            f.reset();
        }
        self.geq.iter_mut().for_each(Biquad::reset);
        for p in [
            &mut self.v1a_lead_lp,
            &mut self.v1a_lp,
            &mut self.v1b_lp,
            &mut self.v2a_lp,
            &mut self.v2b_lp,
            &mut self.v3a_lp,
        ] {
            p.reset();
        }
        self.xfmr_lp.reset();
        self.os.reset();
        self.lead_os.reset();
        self.power_os.reset();
        self.pre_dc.reset();
        self.power_dc.reset();
        self.reverb.reset();
        self.sag_env = 0.0;
        self.countdown = 0;
    }

    /// Snap the switch ramps to `c` (on load / reset, so the first block doesn't fade in).
    pub fn settle(&mut self, c: &Controls) {
        self.ch_ramp.value = if c.lead { 1.0 } else { 0.0 };
        self.rev_send.value = if c.reverb_on { 1.0 } else { 0.0 };
        self.master_ramp.value = self.master_target(c);
        self.standby_ramp.value = if c.standby { 0.0 } else { 1.0 };
        self.update_filters(c);
    }

    fn update_filters(&mut self, c: &Controls) {
        let sr = self.sr;
        // Bright cap across the rhythm volume pot: a big treble lift at low volume that fades
        // as the pot opens up. VOICING: corner from the bright cap value.
        let bright_db = if c.bright { 2.0 + 7.0 * (1.0 - c.rhythm_volume / 10.0).powf(1.5) } else { 0.0 };
        self.bright.set_high_shelf(1800.0, 0.7, bright_db, sr);

        let [b, m, t] = tone_filters(c, sr);
        self.bass.copy_coefficients(&b);
        self.mid.copy_coefficients(&m);
        self.treble.copy_coefficients(&t);
        // Presence works on the 5-10 kHz harmonics only (manual).
        self.presence.set_peaking(7000.0, 0.9, knob_db(c.presence, 10.0), sr);
        // Coefficients only: keep each filter's state.
        for (f, n) in self.geq.iter_mut().zip(geq_filters(c, sr)) {
            f.copy_coefficients(&n);
        }

        // Speaker load vs the virtual 8 Ω cab: a mismatch changes how hard the speaker's own
        // impedance peaks (bass resonance, voice-coil rise) push back on the output stage.
        let (low_db, high_db) = match c.load {
            Load::Ohm4 => (2.5, 2.0),
            Load::Ohm8 => (0.0, 0.0),
            Load::Ohm16 => (-1.5, -1.5),
        };
        self.load_low.set_peaking(105.0, 1.2, low_db, sr);
        self.load_high.set_high_shelf(3200.0, 0.7, high_db, sr);
    }

    fn master_target(&self, c: &Controls) -> f32 {
        if c.fs_boost_mode {
            // Master bypassed (wide open); the footswitch adds the boost set by the master knob.
            let boost = if c.boost_mute_pressed { c.master / 10.0 * BOOST_MAX_DB } else { 0.0 };
            rage_dsp::db_to_gain(boost)
        } else if c.boost_mute_pressed {
            0.0
        } else {
            audio_taper(c.master)
        }
    }

    /// One sample through the whole amp (pre-cab). `c` may change every sample; filters follow
    /// it every 16 samples.
    #[inline]
    pub fn process(&mut self, x: f32, c: &Controls) -> f32 {
        if self.countdown == 0 {
            self.update_filters(c);
            self.countdown = 16;
        }
        self.countdown -= 1;

        // ---- Preamp: both channels run all the time so switching is instant and click-free ----
        let lead_w = self.ch_ramp.next(if c.lead { 1.0 } else { 0.0 });
        let x = self.input_hp.process(x);

        // VOICING: stage gains, to be matched to the schematic's plate/cathode resistors.
        let rhy_vol = audio_taper(c.rhythm_volume);
        let drive = 0.08 + 0.92 * audio_taper(c.drive);
        let gain_sw = c.gain_switch;
        let (v1a, v1b, v2a, v2b, v3a) =
            (&mut self.v1a_lp, &mut self.v1b_lp, &mut self.v2a_lp, &mut self.v2b_lp, &mut self.v3a_lp);
        let v1a_l = &mut self.v1a_lead_lp;
        let mut v1a_lead = |s: f32| v1a_l.lowpass(shaper::triode(s * 5.0, 0.12));
        // Bright and tight filters sit on V1a's output in the real circuit; V1a is close to
        // linear at guitar levels, so running them at 1x on its input is equivalent and keeps
        // the oversampled core small. Each channel runs its own copy of V1a inside its own
        // oversampler (same latency, so the crossfade stays phase-aligned).
        let r_in = self.bright.process(x);
        let l_in = self.lead_tight.process(x);
        let rhythm = self.os.process(r_in, |s| {
            let a = v1a.lowpass(shaper::triode(s * 5.0, 0.12));
            v1b.lowpass(shaper::triode(a * rhy_vol * 2.2, 0.08)) * 0.9
        });
        let lead = self.lead_os.process(l_in, |s| {
            let a = v1a_lead(s);
            let mut l = v2a.lowpass(shaper::triode(a * drive * 9.0, 0.22));
            if gain_sw {
                l = v2b.lowpass(shaper::triode(l * 6.0, 0.30));
            }
            v3a.lowpass(shaper::triode(l * 2.4, 0.10))
        });
        let lead = lead * audio_taper(c.lead_volume) * 2.2;
        let rhythm = rhythm * 2.4;
        let pre = self.pre_dc.process(rhythm * (1.0 - lead_w) + lead * lead_w);

        // ---- Active tone ----
        let toned = self.treble.process(self.mid.process(self.bass.process(pre)));

        // ---- Graphic EQ on the assigned channel only (follows the channel crossfade) ----
        let mut eqd = toned;
        for f in self.geq.iter_mut() {
            eqd = f.process(eqd);
        }
        let eq_w = if c.eq_on_lead { lead_w } else { 1.0 - lead_w };
        let shaped = toned + (eqd - toned) * eq_w;

        // ---- Reverb: footswitch cuts only the send ----
        let send = self.rev_send.next(if c.reverb_on { 1.0 } else { 0.0 });
        let rin = self.rev_lp.process(self.rev_hp.process(shaped)) * send;
        let (wl, wr) = self.reverb.process(rin, rin);
        let rev_level = audio_taper(c.reverb) * 1.6;
        let wet = shaped + 0.5 * (wl + wr) * rev_level;

        // ---- Master / FS boost / mute ----
        let mg = self.master_ramp.next(self.master_target(c));

        // ---- Power amp ----
        let (drive_scale, out_scale, sag_amt) = match c.power {
            Power::W100 => (1.0, 1.0, 0.25),
            Power::W50 => (1.41, 0.707, 0.45),
            Power::W25 => (2.0, 0.5, 0.7),
        };
        let load_drive = match c.load {
            Load::Ohm4 => 1.12,
            Load::Ohm8 => 1.0,
            Load::Ohm16 => 0.9,
        };
        let el34 = c.tubes == Tubes::El34;
        let mut fed = wet * mg * 1.9 * drive_scale * load_drive;
        if el34 {
            fed = self.el34_mid.process(fed) * 1.18;
        }
        fed = self.load_high.process(self.load_low.process(fed));
        let sag = 1.0 / (1.0 + sag_amt * self.sag_env * 2.0);
        let fed = fed * sag;
        let p = self.power_os.process(fed, |s| {
            if el34 {
                // EL34: earlier, grittier break-up with a firmer knee.
                shaper::rounded_hard_clip(s * 1.1, 0.45) * 0.92
            } else {
                // 6L6: rounder, more headroom, slight asymmetry from push-pull mismatch.
                shaper::soft_clip(s * 0.95 + 0.02) - shaper::soft_clip(0.02)
            }
        });
        let env_in = p.abs();
        let coef = if env_in > self.sag_env { self.sag_att } else { self.sag_rel };
        self.sag_env = env_in + (self.sag_env - env_in) * coef;

        let y = self.xfmr_lp.lowpass(self.xfmr_hp.process(self.power_dc.process(p)));
        let y = self.presence.process(y) * out_scale;

        // ---- Standby ----
        y * self.standby_ramp.next(if c.standby { 0.0 } else { 1.0 })
    }
}
