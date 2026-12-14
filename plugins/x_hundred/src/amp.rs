//! The X-Hundred signal path, free of plugin-framework types so it can be unit tested.
//!
//! ```text
//!  in ─┬─ V1a (unbypassed) ─ bridged-T mid scoop ─ RHYTHM pot ─ op-amp (+BRIGHT) ──┐ FET channel
//!      │                                                                           ├─ switch, summing
//!      └─ V1b (cathode-bypassed) ─ HI GAIN shunt ─ DRIVE pot ─ V2a ─ V2b ─         │ op-amp
//!                                    treble-cut network ─ LEAD pot ────────────────┘
//!   ─> BASS / MID / TREBLE (active) ─> 5-band gyrator GRAPHIC EQ (assigned channel only)
//!   ─> + REVERB (footswitch cuts the send only)
//!   ─> MASTER, or FS BOOST mode (master bypassed, knob = 0..+9 dB footswitch boost) / MUTE
//!   ─> phase inverter + 4 x 6L6 / EL34, 100 / 50 / 25 W, supply sag, 4 / 8 / 16 Ω load
//!   ─> PRESENCE ─> output transformer (line out = this, flat)
//! ```
//!
//! Signals are in volts (1.0 = 1 V; a guitar peaks around 0.1-0.5 V). Values marked `SCHEMATIC:`
//! come from the Series IV schematic (rev C, 29 Apr 2008), with part numbers. The sheet does not
//! include the lead-channel tube board (V12) or the active tone / presence board, so values marked
//! `VOICING:` are still estimates.

use rage_dsp::{shaper, Biquad, DcBlocker, Fdn, OnePole, Oversampler};

const OS: usize = 4;

/// VOICING (owner's request, 2026-12-14): a classic 5-band amp EQ instead of the schematic's
/// gyrator centres (85, 152, 498, 1525, 3360 Hz), which bunched two bands in the lows and left
/// gaps. Broad, evenly spaced bands that overlap, so every fader is clearly audible.
pub const GEQ_FREQS: [f32; 5] = [80.0, 240.0, 750.0, 2200.0, 5000.0];
/// Panel legend for the faders.
pub const GEQ_LABELS: [&str; 5] = ["80", "240", "750", "2.2K", "5K"];
const GEQ_Q: [f32; 5] = [0.9, 1.0, 1.0, 1.0, 0.9];
/// Manual: "up to 18 dB of boost or cut".
pub const GEQ_RANGE_DB: f32 = 18.0;
/// Manual: boost "up to 9 dB".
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

/// Every panel control as a plain value (knobs 0..10, EQ faders in dB).
#[derive(Clone, Copy, Debug)]
pub struct Controls {
    pub lead: bool,
    pub rhythm_volume: f32,
    pub bright: bool,
    pub drive: f32,
    pub hi_gain: bool,
    pub lead_volume: f32,
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
    pub presence: f32,
    pub reverb: f32,
    pub reverb_on: bool,
    pub geq: [f32; 5],
    /// Graphic EQ in (both channels) or bypassed.
    pub eq_on: bool,
    pub master: f32,
    /// FS BOOST switch: master bypassed, master knob sets the footswitch boost.
    pub fs_boost_mode: bool,
    /// The boost/mute footswitch: mutes in normal mode, boosts in FS BOOST mode.
    pub boost_mute_pressed: bool,
    /// Mains POWER switch.
    pub power_on: bool,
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
            hi_gain: false,
            lead_volume: 5.0,
            bass: 5.0,
            mid: 5.0,
            treble: 5.0,
            presence: 5.0,
            reverb: 2.0,
            reverb_on: true,
            geq: [0.0; 5],
            eq_on: true,
            master: 5.0,
            fs_boost_mode: false,
            boost_mute_pressed: false,
            power_on: true,
            power: Power::W100,
            tubes: Tubes::SixL6,
            load: Load::Ohm8,
        }
    }
}

/// A linear ("B") pot whose wiper drives a load `r_load`: the loading bends it into a log-like
/// taper. Returns the normalised gain (1 at full rotation). `v` is the knob 0..10.
#[inline]
pub fn loaded_taper(v: f32, r_pot: f32, r_load: f32) -> f32 {
    let t = (v / 10.0).clamp(0.0, 1.0);
    t * r_load / (r_load + t * (1.0 - t) * r_pot)
}

/// Audio ("A") taper pot: about 10% at half rotation.
#[inline]
pub fn audio_taper(v: f32) -> f32 {
    let t = (v / 10.0).clamp(0.0, 1.0);
    (10f32.powf(2.0 * t) - 1.0) / 99.0
}

/// Knob 0..10 to a symmetric boost/cut in dB (5 = flat).
#[inline]
fn knob_db(v: f32, range: f32) -> f32 {
    (v / 5.0 - 1.0) * range
}

/// 12AX7 gain stage in volts: `v` is already multiplied by the stage gain; `headroom` is the
/// plate swing in volts.
#[inline]
fn triode_v(v: f32, headroom: f32, bias: f32) -> f32 {
    headroom * shaper::triode(v / headroom, bias)
}

/// 4565 op-amp on ±15 V rails: clean until about ±13.5 V, then a firm clip.
#[inline]
fn opamp(v: f32) -> f32 {
    13.5 * shaper::rounded_hard_clip(v / 13.5, 0.12)
}

// ---- Circuit-derived filters: analog prototypes (numerator, denominator) for set_analog ----

type Analog = ([f64; 3], [f64; 3]);

/// SCHEMATIC: V11.B cathode (R2 3.3K || C2 0.22u): gain 20 below ~220 Hz rising to 62.
/// Normalised to unity at low frequencies (the stage gain is applied separately).
fn v1b_cathode() -> Analog {
    let tz = 3.3e3 * 0.22e-6;
    let tp = tz * 20.0 / 62.0;
    ([1.0, tz, 0.0], [1.0, tp, 0.0])
}

/// SCHEMATIC: rhythm bridged-T (R17 47K, R18 33K, C12 .0033 bridge, C13 .033 shunt) into the
/// 1M RHYTHM pot: a broad scoop centred near 390 Hz.
fn rhythm_bridged_t() -> Analog {
    let (r1, r2, c1, c2, rl) = (47e3, 33e3, 3.3e-9, 33e-9, 1e6);
    let (a0, a1) = (1.0 / r1 + 1.0 / r2, c2);
    let (b0, b1) = (1.0 / r2 + 1.0 / rl, c1);
    let num = [1.0 / r1, c1 * r2 * a0, c1 * r2 * a1];
    let den = [r2 * a0 * b0 - 1.0 / r2, r2 * (a0 * b1 + a1 * b0), r2 * a1 * b1];
    (num, den)
}

/// SCHEMATIC: rhythm op-amp A7 (R21 33K feedback; R20 6.8K, R42 2.2K + C47 .0068 to ground;
/// BRIGHT adds R83 3.3K + C19 0.01u): gain 1 + R21 / Z(s).
fn rhythm_opamp(bright: bool) -> Analog {
    let r21 = 33e3;
    let g0 = 1.0 + r21 / 6.8e3;
    let ta = 2.2e3 * 6.8e-9;
    let ka = r21 / 2.2e3;
    if !bright {
        ([g0, (g0 + ka) * ta, 0.0], [1.0, ta, 0.0])
    } else {
        let tb = 3.3e3 * 10e-9;
        let kb = r21 / 3.3e3;
        let num = [g0, g0 * (ta + tb) + ka * ta + kb * tb, (g0 + ka + kb) * ta * tb];
        (num, [1.0, ta + tb, ta * tb])
    }
}

/// SCHEMATIC: lead return network (R94 220K series, C15 .0033 + R12 82K shunt) loaded by the
/// 1M LEAD pot: a treble-cut shelf (about -10 dB above 600 Hz).
fn lead_return() -> Analog {
    let (r94, r12, c, rl) = (220e3, 82e3, 3.3e-9, 1e6);
    ([rl, rl * c * r12, 0.0], [r94 + rl, c * (r94 * (r12 + rl) + rl * r12), 0.0])
}

/// The active Bass / Mid / Treble filters for `c` (5 = flat). Also drawn by the editor.
/// VOICING: the active tone board is not on the schematic sheet.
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
    for (i, b) in f.iter_mut().enumerate() {
        b.set_peaking(GEQ_FREQS[i], GEQ_Q[i], c.geq[i].clamp(-GEQ_RANGE_DB, GEQ_RANGE_DB), sr);
    }
    f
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

/// Filters that run inside the oversampled rhythm core (designed at the high rate).
#[derive(Default)]
struct RhythmCore {
    v1a_lp: OnePole,
    bridged_t: Biquad,
    coupling: Biquad,
    opamp: Biquad,
    bright: bool,
}

/// Filters that run inside the oversampled lead core.
#[derive(Default)]
struct LeadCore {
    cathode: Biquad,
    v1b_lp: OnePole,
    v2a_hp: Biquad,
    v2a_lp: OnePole,
    v2b_hp: Biquad,
    v2b_lp: OnePole,
    v2c_hp: Biquad,
    v2c_lp: OnePole,
    mid_push: Biquad,
    tight: Biquad,
    bite: Biquad,
    scoop: Biquad,
    defizz: Biquad,
    thump: Biquad,
    ret: Biquad,
    comp_env: f32,
    comp_att: f32,
    comp_rel: f32,
}

pub struct Amp {
    sr: f32,
    input_hp: Biquad,
    rhythm_os: Oversampler,
    lead_os: Oversampler,
    rhythm: RhythmCore,
    lead: LeadCore,
    pre_dc: DcBlocker,
    ch_ramp: Ramp,
    eq_ramp: Ramp,

    bass: Biquad,
    mid: Biquad,
    treble: Biquad,
    geq: [Biquad; 5],

    rev_hp: Biquad,
    rev_lp: Biquad,
    reverb: Fdn,
    rev_send: Ramp,

    master_ramp: Ramp,
    power_ramp: Ramp,

    power_os: Oversampler,
    el34_mid: Biquad,
    load_low: Biquad,
    load_high: Biquad,
    xfmr_hp: Biquad,
    xfmr_lp: OnePole,
    pi_hp: Biquad,
    depth: Biquad,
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
            rhythm_os: Oversampler::new(OS, 16),
            lead_os: Oversampler::new(OS, 16),
            rhythm: RhythmCore::default(),
            lead: LeadCore::default(),
            pre_dc: DcBlocker::default(),
            ch_ramp: Ramp::default(),
            eq_ramp: Ramp::default(),
            bass: Biquad::default(),
            mid: Biquad::default(),
            treble: Biquad::default(),
            geq: [Biquad::default(); 5],
            rev_hp: Biquad::default(),
            rev_lp: Biquad::default(),
            reverb: Fdn::new(sr),
            rev_send: Ramp::default(),
            master_ramp: Ramp::default(),
            power_ramp: Ramp::default(),
            power_os: Oversampler::new(2, 16),
            el34_mid: Biquad::default(),
            load_low: Biquad::default(),
            load_high: Biquad::default(),
            xfmr_hp: Biquad::default(),
            xfmr_lp: OnePole::default(),
            pi_hp: Biquad::default(),
            depth: Biquad::default(),
            presence: Biquad::default(),
            power_dc: DcBlocker::default(),
            sag_env: 0.0,
            sag_att: 0.0,
            sag_rel: 0.0,
            countdown: 0,
        };
        a.design(sr);
        a
    }

    pub fn latency(&self) -> u32 {
        self.rhythm_os.latency() + self.power_os.latency()
    }

    fn design(&mut self, sr: f32) {
        self.sr = sr;
        let os = sr * OS as f32;
        self.input_hp.set_highpass(20.0, 0.6, sr);

        let r = &mut self.rhythm;
        r.v1a_lp.set_cutoff(16000.0, os);
        let (b, a) = rhythm_bridged_t();
        r.bridged_t.set_analog(b, a, os);
        // SCHEMATIC: C94 .01 into R22 470K.
        r.coupling.set_highpass(34.0, 0.6, os);
        let (b, a) = rhythm_opamp(false);
        r.opamp.set_analog(b, a, os);
        r.bright = false;

        let l = &mut self.lead;
        let (b, a) = v1b_cathode();
        l.cathode.set_analog(b, a, os);
        l.v1b_lp.set_cutoff(14000.0, os);
        // VOICING: lead board (V12) coupling caps and Miller roll-off.
        // Each stage rolls off a little more treble (Miller capacitance grows with the gain) and
        // a little more bass (smaller coupling caps), so the clipping stays tight and smooth.
        // Tight: low end trimmed before the clipping so palm mutes stay focused; a little
        // upper-mid bite and mid push so it cuts like a modern high-gain head.
        l.tight.set_highpass(120.0, 0.6, os);
        l.bite.set_high_shelf(2600.0, 0.7, 2.5, os);
        l.mid_push.set_peaking(1700.0, 0.8, 3.0, os);
        l.v2a_hp.set_highpass(90.0, 0.6, os);
        l.v2a_lp.set_cutoff(6500.0, os);
        l.v2b_hp.set_highpass(150.0, 0.6, os);
        l.v2b_lp.set_cutoff(5000.0, os);
        l.v2c_hp.set_highpass(110.0, 0.6, os);
        l.v2c_lp.set_cutoff(5200.0, os);
        // Takes the edge off the top harmonics that read as fizz through a cab.
        l.defizz.set_lowpass(7500.0, 0.6, os);
        // Post-clip mid scoop for the modern high-gain voice.
        l.scoop.set_peaking(650.0, 0.8, -4.0, os);
        // The low end is cut before the hard-clipping stages (no flub, no harsh low-note
        // splatter) and put back before the last, gentlest one, so chugs thump but stay tight.
        l.thump.set_peaking(95.0, 0.9, 6.0, os);
        // Tube compression: the stages' bias shifts with the signal (grid current charging the
        // coupling caps), squeezing the attack and holding the sustain.
        l.comp_att = (-1.0 / (0.004 * os)).exp();
        l.comp_rel = (-1.0 / (0.150 * os)).exp();
        let (b, a) = lead_return();
        l.ret.set_analog(b, a, os);

        self.pre_dc.set_sample_rate(sr);
        self.power_dc.set_sample_rate(sr);
        self.ch_ramp.set_time(8.0, sr);
        self.eq_ramp.set_time(8.0, sr);
        self.rev_send.set_time(15.0, sr);
        self.master_ramp.set_time(10.0, sr);
        self.power_ramp.set_time(60.0, sr);
        self.rev_hp.set_highpass(380.0, 0.7, sr);
        self.rev_lp.set_lowpass(4200.0, 0.7, sr);
        self.reverb.set_params(0.55, 2.2, 3800.0);
        self.xfmr_hp.set_highpass(48.0, 0.65, sr);
        // VOICING: phase-inverter coupling keeps sub-bass out of the output tubes (no flubby
        // low-end clipping); the speaker's resonance against the output impedance puts the
        // thump back into the power stage, where it gets squashed with the rest.
        self.pi_hp.set_highpass(75.0, 0.6, sr);
        self.depth.set_peaking(100.0, 1.0, 2.5, sr);
        self.xfmr_lp.set_cutoff(9500.0, sr);
        self.el34_mid.set_peaking(1400.0, 0.8, 2.5, sr);
        self.sag_att = (-1.0 / (0.006 * sr)).exp();
        self.sag_rel = (-1.0 / (0.140 * sr)).exp();
    }

    pub fn reset(&mut self) {
        let r = &mut self.rhythm;
        r.v1a_lp.reset();
        for f in [&mut r.bridged_t, &mut r.coupling, &mut r.opamp] {
            f.reset();
        }
        let l = &mut self.lead;
        for f in [
            &mut l.cathode,
            &mut l.v2a_hp,
            &mut l.v2b_hp,
            &mut l.v2c_hp,
            &mut l.mid_push,
            &mut l.tight,
            &mut l.bite,
            &mut l.defizz,
            &mut l.scoop,
            &mut l.thump,
            &mut l.ret,
        ] {
            f.reset();
        }
        for p in [&mut l.v1b_lp, &mut l.v2a_lp, &mut l.v2b_lp, &mut l.v2c_lp, &mut self.xfmr_lp] {
            p.reset();
        }
        for f in [
            &mut self.input_hp,
            &mut self.bass,
            &mut self.mid,
            &mut self.treble,
            &mut self.rev_hp,
            &mut self.rev_lp,
            &mut self.el34_mid,
            &mut self.load_low,
            &mut self.load_high,
            &mut self.xfmr_hp,
            &mut self.pi_hp,
            &mut self.depth,
            &mut self.presence,
        ] {
            f.reset();
        }
        self.geq.iter_mut().for_each(Biquad::reset);
        self.rhythm_os.reset();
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
        self.eq_ramp.value = if c.eq_on { 1.0 } else { 0.0 };
        self.rev_send.value = if c.reverb_on { 1.0 } else { 0.0 };
        self.master_ramp.value = self.master_target(c);
        self.power_ramp.value = if c.power_on { 1.0 } else { 0.0 };
        self.update_filters(c);
    }

    fn update_filters(&mut self, c: &Controls) {
        let sr = self.sr;
        if c.bright != self.rhythm.bright {
            let (b, a) = rhythm_opamp(c.bright);
            self.rhythm.opamp.set_analog(b, a, sr * OS as f32);
            self.rhythm.bright = c.bright;
        }
        let [b, m, t] = tone_filters(c, sr);
        self.bass.copy_coefficients(&b);
        self.mid.copy_coefficients(&m);
        self.treble.copy_coefficients(&t);
        // Manual: presence works on the 5-10 kHz harmonics only. VOICING: not on the sheet.
        self.presence.set_peaking(7000.0, 0.9, knob_db(c.presence, 10.0), sr);
        for (f, n) in self.geq.iter_mut().zip(geq_filters(c, sr)) {
            f.copy_coefficients(&n);
        }
        // Speaker load vs the virtual 8 Ω speaker: a mismatch changes how hard the speaker's own
        // impedance peaks push back on the output stage.
        let (low_db, high_db) = match c.load {
            Load::Ohm4 => (2.5, 2.0),
            Load::Ohm8 => (0.0, 0.0),
            Load::Ohm16 => (-1.5, -1.5),
        };
        self.load_low.set_peaking(105.0, 1.2, low_db, sr);
        self.load_high.set_high_shelf(3200.0, 0.7, high_db, sr);
    }

    /// Master stage gain. SCHEMATIC: MASTER is P14 B50K into R88 22K (virtual earth).
    fn master_target(&self, c: &Controls) -> f32 {
        if c.fs_boost_mode {
            let boost = if c.boost_mute_pressed { c.master / 10.0 * BOOST_MAX_DB } else { 0.0 };
            rage_dsp::db_to_gain(boost)
        } else if c.boost_mute_pressed {
            0.0
        } else {
            loaded_taper(c.master, 50e3, 22e3)
        }
    }

    /// One sample through the whole amp (pre-cab). Output is roughly ±1 at full power.
    #[inline]
    pub fn process(&mut self, x: f32, c: &Controls) -> f32 {
        if self.countdown == 0 {
            self.update_filters(c);
            self.countdown = 16;
        }
        self.countdown -= 1;

        let lead_w = self.ch_ramp.next(if c.lead { 1.0 } else { 0.0 });
        let x = self.input_hp.process(x);

        // ---- Rhythm: V11.A, bridged-T, RHYTHM pot (B1M into R22 470K), op-amp A7 ----
        let rhy_vol = loaded_taper(c.rhythm_volume, 1e6, 470e3);
        let r = &mut self.rhythm;
        let rhythm = self.rhythm_os.process(x, |s| {
            // SCHEMATIC: V11.A, R16 100K plate, R15 3.3K unbypassed: gain ~20.
            let v = r.v1a_lp.lowpass(triode_v(s * 20.0, 60.0, 0.10));
            let v = r.bridged_t.process(v) * rhy_vol;
            opamp(r.opamp.process(r.coupling.process(v)))
        });

        // ---- Lead: V11.B, HI GAIN shunt, DRIVE, lead board, return network, LEAD pot ----
        // SCHEMATIC: R3 100K into the A500K DRIVE pot; HI GAIN off shunts it with R109 6.8K.
        let shunt = if c.hi_gain { 500e3 / 600e3 } else { 6.7e3 / 106.7e3 };
        let drive = audio_taper(c.drive) * shunt;
        let l = &mut self.lead;
        let lead = self.lead_os.process(x, |s| {
            // SCHEMATIC: V11.B, R1 100K plate, R2 3.3K || C2 0.22u cathode.
            let v = l.v1b_lp.lowpass(triode_v(l.cathode.process(s) * 20.0, 60.0, 0.12));
            // VOICING: lead board (not on the sheet): three cascaded stages, the last one a
            // cold-biased clipper. Spreading the gain over more, gentler stages saturates more
            // smoothly than two hard-driven ones.
            let v = l.mid_push.process(l.bite.process(l.tight.process(v * drive)));
            let v = l.v2a_lp.lowpass(triode_v(l.v2a_hp.process(v) * LEAD_G1, 45.0, 0.22));
            let e = v.abs() / 45.0;
            let k = if e > l.comp_env { l.comp_att } else { l.comp_rel };
            l.comp_env = e + (l.comp_env - e) * k;
            let squeeze = 1.0 / (1.0 + LEAD_COMP * l.comp_env);
            let v = l.v2b_lp.lowpass(triode_v(l.v2b_hp.process(v * 0.5 * squeeze) * LEAD_G2, 45.0, 0.25));
            let v = l.thump.process(l.v2c_hp.process(v * 0.3));
            let v = l.v2c_lp.lowpass(triode_v(v * LEAD_G3, 40.0, 0.28));
            l.ret.process(l.scoop.process(l.defizz.process(v)))
        });

        // ---- FET channel switch into summing amp A2.A (R33 47K feedback) ----
        // SCHEMATIC: rhythm via R8 100K (x0.47); lead via R34 220K from the LEAD pot (x0.21).
        let lead = lead * loaded_taper(c.lead_volume, 1e6, 220e3) * 0.21 * LEAD_TRIM;
        let rhythm = rhythm * 0.47 * RHYTHM_TRIM;
        let pre = self.pre_dc.process(rhythm * (1.0 - lead_w) + lead * lead_w);

        // ---- Active tone ----
        let toned = self.treble.process(self.mid.process(self.bass.process(pre)));

        // ---- Graphic EQ on both channels, with an in/out switch ----
        let mut eqd = toned;
        for f in self.geq.iter_mut() {
            eqd = f.process(eqd);
        }
        let eq_w = self.eq_ramp.next(if c.eq_on { 1.0 } else { 0.0 });
        let shaped = toned + (eqd - toned) * eq_w;

        // ---- Reverb: footswitch cuts only the send. SCHEMATIC: P8 B50K into R53 10K ----
        let send = self.rev_send.next(if c.reverb_on { 1.0 } else { 0.0 });
        let rin = self.rev_lp.process(self.rev_hp.process(shaped)) * send;
        let (wl, wr) = self.reverb.process(rin, rin);
        let wet = shaped + 0.5 * (wl + wr) * loaded_taper(c.reverb, 50e3, 10e3) * 1.4;

        // ---- Master / FS boost / mute ----
        let mg = self.master_ramp.next(self.master_target(c));

        // ---- Power amp (V13 phase inverter + 4 output tubes) ----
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
        let mut fed = wet * mg / POWER_FULL_V * drive_scale * load_drive;
        if el34 {
            fed = self.el34_mid.process(fed) * 1.18;
        }
        fed = self.depth.process(self.pi_hp.process(self.load_high.process(self.load_low.process(fed))));
        let fed = fed / (1.0 + sag_amt * self.sag_env * 2.0);
        let p = self.power_os.process(fed, |s| {
            if el34 {
                shaper::rounded_hard_clip(s * 1.1, 0.45) * 0.92
            } else {
                shaper::soft_clip(s * 0.95 + 0.02) - shaper::soft_clip(0.02)
            }
        });
        let env_in = p.abs();
        let coef = if env_in > self.sag_env { self.sag_att } else { self.sag_rel };
        self.sag_env = env_in + (self.sag_env - env_in) * coef;

        let y = self.xfmr_lp.lowpass(self.xfmr_hp.process(self.power_dc.process(p)));
        let y = self.presence.process(y) * out_scale;
        y * self.power_ramp.next(if c.power_on { 1.0 } else { 0.0 })
    }
}

/// VOICING: balances the missing lead board's output level against the rhythm channel.
const LEAD_TRIM: f32 = 3.9;
/// VOICING: lifts the clean channel so it sits near the lead channel's level (owner's request).
const RHYTHM_TRIM: f32 = 1.6;
/// VOICING: lead board stage gains.
const LEAD_G1: f32 = 90.0;
const LEAD_G2: f32 = 55.0;
const LEAD_G3: f32 = 18.0;
/// VOICING: how hard the preamp tube compression squeezes.
const LEAD_COMP: f32 = 2.5;
/// VOICING: master-stage output that drives the power amp to full power (V13 sensitivity).
const POWER_FULL_V: f32 = 6.0;

#[cfg(test)]
mod tests {
    use super::*;

    fn mag(f: Analog, hz: f64) -> f64 {
        let (b, a) = f;
        let w = 2.0 * std::f64::consts::PI * hz;
        let ev = |c: [f64; 3]| {
            let (re, im) = (c[0] - c[2] * w * w, c[1] * w);
            (re * re + im * im).sqrt()
        };
        ev(b) / ev(a)
    }

    #[test]
    fn circuit_filters_have_the_expected_shapes() {
        let t = rhythm_bridged_t();
        assert!(mag(t, 390.0) < 0.6 * mag(t, 20.0), "bridged-T: no scoop vs lows");
        assert!(mag(t, 390.0) < 0.6 * mag(t, 10000.0), "bridged-T: no scoop vs highs");
        let (off, on) = (rhythm_opamp(false), rhythm_opamp(true));
        assert!((mag(off, 20.0) - 5.85).abs() < 0.05);
        assert!(mag(off, 15000.0) > 2.5 * mag(off, 20.0));
        assert!(mag(on, 5000.0) > 1.2 * mag(off, 5000.0));
        let r = lead_return();
        assert!(mag(r, 3000.0) < 0.4 * mag(r, 50.0));
        let k = v1b_cathode();
        assert!((mag(k, 20000.0) - 3.1).abs() < 0.1);
    }

    #[test]
    fn tapers_are_monotonic_and_end_at_one() {
        let fs: [fn(f32) -> f32; 3] = [|v| loaded_taper(v, 50e3, 22e3), |v| loaded_taper(v, 1e6, 470e3), audio_taper];
        for f in fs {
            assert!(f(0.0).abs() < 1e-6 && (f(10.0) - 1.0).abs() < 1e-6);
            let mut prev = 0.0;
            for i in 1..=100 {
                let y = f(i as f32 / 10.0);
                assert!(y >= prev);
                prev = y;
            }
        }
    }
}
