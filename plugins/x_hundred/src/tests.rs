use super::amp::{Amp, Controls, Power, Tubes};
use super::*;

const SR: f32 = 48000.0;

fn plugin_with(f: impl FnOnce(&mut XHundredParams)) -> XHundred {
    let mut params = XHundredParams::default();
    f(&mut params);
    let p = XHundred { params: Arc::new(params), ..Default::default() };
    for fp in p.params.float_params() {
        rage_test::reset_smoother(fp, SR);
    }
    p
}

/// Run the bare amp (no cab) over `input` with fixed controls.
fn run_amp(input: &[f32], c: &Controls) -> Vec<f32> {
    let mut amp = Amp::new(SR);
    amp.settle(c);
    input.iter().map(|&x| amp.process(x, c)).collect()
}

fn sine(freq: f32, amp: f32, secs: f32) -> Vec<f32> {
    (0..(secs * SR) as usize).map(|i| amp * (std::f32::consts::TAU * freq * i as f32 / SR).sin()).collect()
}

/// Ratio of energy above `split` Hz (crude: first difference emphasises highs).
fn brightness(x: &[f32]) -> f32 {
    let d: Vec<f32> = x.windows(2).map(|w| w[1] - w[0]).collect();
    rage_test::rms(&d) / rage_test::rms(x).max(1e-9)
}

#[test]
fn riff_is_gain_staged_on_both_channels_and_layouts() {
    let input = rage_test::guitar::chug_riff(SR);
    for lead in [false, true] {
        for gain in [false, true] {
            for channels in [1, 2] {
                let mut p = plugin_with(|p| {
                    p.lead = named_bool("Channel", lead, "Rhythm", "Lead");
                    p.gain_switch = named_bool("Gain", gain, "Off", "On");
                });
                let out = rage_test::render(&mut p, &input, channels, SR);
                rage_test::assert_sane(&out);
                let (pk, rms) = (rage_test::peak(&out[0]), rage_test::rms(&out[0]));
                assert!(rms > 0.02, "lead={lead} gain={gain}: too quiet, rms {rms}");
                assert!(pk < 0.8, "lead={lead} gain={gain}: too hot, peak {pk}");
                if channels == 2 {
                    assert_eq!(out[0], out[1]);
                }
            }
        }
    }
}

/// Total harmonic distortion of a steady `freq` sine response (fundamental projected out).
fn thd(y: &[f32], freq: f32) -> f32 {
    let w = std::f32::consts::TAU * freq / SR;
    let (mut s, mut c, mut total) = (0.0f64, 0.0f64, 0.0f64);
    let mean = y.iter().map(|&v| v as f64).sum::<f64>() / y.len() as f64;
    for (i, &v) in y.iter().enumerate() {
        let v = v as f64 - mean;
        s += v * (w * i as f32).sin() as f64;
        c += v * (w * i as f32).cos() as f64;
        total += v * v;
    }
    let n = y.len() as f64;
    let fund = 2.0 * (s * s + c * c) / (n * n);
    (((total / n) - fund).max(0.0) / fund.max(1e-12)).sqrt() as f32
}

#[test]
fn gain_switch_and_drive_add_distortion() {
    // 4800 samples = exactly 22 periods of 220 Hz. A small signal, so the stages are not all
    // fully saturated and each step up in gain is measurable.
    let input = sine(220.0, 0.02, 0.5);
    let dist = |c: &Controls| thd(&run_amp(&input, c)[14400..19200], 220.0);
    let low = Controls { drive: 2.0, master: 2.0, ..Default::default() };
    let high = Controls { drive: 8.0, ..low };
    let gain = Controls { hi_gain: true, ..high };
    let (l, h, g) = (dist(&low), dist(&high), dist(&gain));
    assert!(h > l * 1.5, "drive adds no distortion: {l} -> {h}");
    assert!(g > h, "gain switch adds no distortion: {h} -> {g}");
}

#[test]
fn bright_switch_lifts_the_treble() {
    let input = rage_test::guitar::jazz_chords(SR);
    for vol in [2.0, 8.0] {
        let base = Controls { lead: false, rhythm_volume: vol, ..Default::default() };
        let on = Controls { bright: true, ..base };
        let lift = brightness(&run_amp(&input, &on)) / brightness(&run_amp(&input, &base));
        assert!(lift > 1.05, "bright did little at volume {vol}: {lift}");
    }
}

#[test]
fn graphic_eq_works_on_both_channels_and_bypasses() {
    let level = |freq: f32, band: usize, lead: bool, eq_on: bool, db: f32| {
        let input = sine(freq, 0.02, 0.4);
        let mut geq = [0.0; 5];
        geq[band] = db;
        let c = Controls { lead, eq_on, geq, drive: 1.0, ..Default::default() };
        rage_test::rms(&run_amp(&input, &c)[9600..])
    };
    for lead in [false, true] {
        for (band, &f) in amp::GEQ_FREQS.iter().enumerate() {
            let boost = level(f, band, lead, true, 12.0) / level(f, band, lead, true, 0.0);
            let cut = level(f, band, lead, true, -12.0) / level(f, band, lead, true, 0.0);
            assert!(boost > 1.6, "band {band} lead={lead}: boost too weak ({boost})");
            assert!(cut < 0.6, "band {band} lead={lead}: cut too weak ({cut})");
        }
    }
    let bypassed = level(750.0, 2, false, false, 12.0) / level(750.0, 2, false, false, 0.0);
    assert!((bypassed - 1.0).abs() < 0.02, "EQ off should bypass: {bypassed}");
}

#[test]
fn reverb_footswitch_cuts_the_send_but_lets_the_tail_ring() {
    let mut input = rage_test::guitar::pluck(196.0, 0.3, 0.0, SR, 3);
    input.resize((SR * 1.2) as usize, 0.0);
    let on = Controls { reverb: 7.0, ..Default::default() };
    let off = Controls { reverb_on: false, ..on };
    let tail = |c: &Controls| rage_test::rms(&run_amp(&input, c)[(SR * 0.6) as usize..]);
    assert!(tail(&on) > 5.0 * tail(&off), "no reverb tail");

    // Switching the send off mid-note keeps what's already in the tank.
    let mut amp = Amp::new(SR);
    amp.settle(&on);
    let split = (SR * 0.3) as usize;
    let mut y = Vec::new();
    for (i, &x) in input.iter().enumerate() {
        y.push(amp.process(x, if i < split { &on } else { &off }));
    }
    assert!(rage_test::rms(&y[(SR * 0.6) as usize..]) > 2.0 * tail(&off));
}

#[test]
fn master_mute_and_fs_boost_behave_like_the_manual() {
    let input = sine(220.0, 0.05, 0.4);
    let lvl = |c: Controls| rage_test::rms(&run_amp(&input, &c)[9600..]);
    let base = Controls { lead: false, rhythm_volume: 3.0, master: 3.0, ..Default::default() };
    // Normal mode: footswitch mutes.
    assert!(lvl(Controls { boost_mute_pressed: true, ..base }) < 1e-4);
    // FS BOOST mode: master bypassed (louder than master at 3), footswitch boosts on top.
    let open = lvl(Controls { fs_boost_mode: true, ..base });
    let boosted = lvl(Controls { fs_boost_mode: true, boost_mute_pressed: true, master: 10.0, ..base });
    assert!(open > lvl(base) * 1.5);
    assert!(boosted > open * 1.3, "boost too small: {open} -> {boosted}");
}

#[test]
fn power_switch_silences() {
    let input = sine(220.0, 0.2, 0.5);
    let y = run_amp(&input, &Controls { power_on: false, ..Default::default() });
    assert!(rage_test::peak(&y[4800..]) < 1e-4);
}

#[test]
fn rear_panel_switches_change_the_power_amp() {
    let input = sine(110.0, 0.1, 0.4);
    let base = Controls { master: 8.0, ..Default::default() };
    let y100 = run_amp(&input, &base);
    let y25 = run_amp(&input, &Controls { power: Power::W25, ..base });
    let yel = run_amp(&input, &Controls { tubes: Tubes::El34, ..base });
    assert!(rage_test::rms(&y25) < rage_test::rms(&y100), "25 W should be quieter");
    let diff: f32 = y100.iter().zip(&yel).map(|(a, b)| (a - b).abs()).sum();
    assert!(diff > 1.0, "EL34 sounds identical to 6L6");
}

/// `RAGE_DEMO=1 cargo test -p x_hundred demo -- --nocapture` writes demo WAVs to target/demo/
#[test]
fn demo() {
    if std::env::var("RAGE_DEMO").is_err() {
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/demo");
    let riff = rage_test::guitar::chug_riff(SR);
    let chords = rage_test::guitar::jazz_chords(SR);
    let render = |name: &str, input: &[f32], f: &dyn Fn(&mut XHundredParams)| {
        let mut p = plugin_with(|p| f(p));
        let out = rage_test::render(&mut p, input, 1, SR);
        rage_test::write_wav(&dir.join(name), &out, SR);
    };
    render("x_hundred_rhythm_clean.wav", &chords, &|p| {
        p.lead = named_bool("Channel", false, "Rhythm", "Lead");
        p.bright = named_bool("Bright", true, "Off", "On");
        p.reverb = knob("Reverb", 4.0);
    });
    render("x_hundred_lead_crunch.wav", &riff, &|_| {});
    render("x_hundred_lead_gain.wav", &riff, &|p| {
        p.gain_switch = named_bool("Gain", true, "Off", "On");
        p.drive = knob("Drive", 8.0);
    });
}

#[test]
fn ui_art_decodes_at_2x() {
    use rage_ui::sprite::decode;
    let (w, h) = (crate::editor::WIDTH as usize * 2, crate::editor::HEIGHT as usize * 2);
    let assets: [(&[u8], [usize; 2]); 7] = [
        (include_bytes!("../assets/front.png"), [w, h]),
        (include_bytes!("../assets/rear.png"), [w, h]),
        (include_bytes!("../assets/knob.png"), [152 * 16, 152 * 8]),
        (include_bytes!("../assets/toggle.png"), [64 * 3, 112]),
        (include_bytes!("../assets/eq_cap.png"), [60, 44]),
        (include_bytes!("../assets/led.png"), [32 * 2, 32]),
        (include_bytes!("../assets/footswitch.png"), [96 * 2, 96]),
    ];
    for (bytes, size) in assets {
        assert_eq!(decode(bytes).expect("PNG decodes").size, size);
    }
}

#[test]
#[ignore]
fn print_levels() {
    let riff = rage_test::guitar::chug_riff(SR);
    let chords = rage_test::guitar::jazz_chords(SR);
    for (name, lead, gain, input) in [
        ("rhythm riff", false, false, &riff),
        ("rhythm chords", false, false, &chords),
        ("lead riff", true, false, &riff),
        ("lead gain riff", true, true, &riff),
    ] {
        let mut p = plugin_with(|p| {
            p.lead = named_bool("Channel", lead, "Rhythm", "Lead");
            p.gain_switch = named_bool("Gain", gain, "Off", "On");
        });
        let out = rage_test::render(&mut p, input, 1, SR);
        println!("{name}: rms {:.4} peak {:.3}", rage_test::rms(&out[0]), rage_test::peak(&out[0]));
    }
}

#[test]
#[ignore]
fn print_sustain() {
    let note = rage_test::guitar::pluck(146.8, 3.0, 0.0, SR, 7);
    for (name, gain, drive) in [("crunch", false, 6.0), ("gain", true, 6.0), ("gain d9", true, 9.0)] {
        let c = Controls { lead: true, hi_gain: gain, drive, ..Default::default() };
        let y = run_amp(&note, &c);
        let seg = |a: f32, b: f32| rage_test::rms(&y[(a * SR) as usize..(b * SR) as usize]);
        let (e, l) = (seg(0.1, 0.3), seg(2.5, 2.9));
        println!("{name}: early {e:.3} late {l:.3} sustain {:.1} dB", 20.0 * (l / e).log10());
    }
}

#[test]
fn gate_silences_hiss_at_full_gain() {
    // -80 dBFS hiss into the lead channel with GAIN on and DRIVE at 10.
    let mut s = 1u32;
    let hiss: Vec<f32> = (0..48000)
        .map(|_| {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            ((s >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 2e-4
        })
        .collect();
    let loud = |gate: f32| {
        let mut p = plugin_with(|p| {
            p.gain_switch = named_bool("Gain", true, "Off", "On");
            p.drive = knob("Drive", 10.0);
            p.gate = FloatParam::new("Noise Gate", gate, FloatRange::Linear { min: -96.0, max: -30.0 });
        });
        let out = rage_test::render(&mut p, &hiss, 1, SR);
        rage_test::peak(&out[0][24000..])
    };
    let (open, gated) = (loud(-96.0), loud(-66.0));
    assert!(open > 1e-3, "hiss should be audible with the gate off: {open}");
    assert!(gated < 1e-4, "gate leaked: {gated}");
}

/// One-pole low-pass, for quick band measurements in the voicing probes.
fn lp(x: &[f32], hz: f32) -> Vec<f32> {
    let a = (-std::f32::consts::TAU * hz / SR).exp();
    let mut y = 0.0;
    x.iter()
        .map(|&v| {
            y = v + (y - v) * a;
            y
        })
        .collect()
}

#[test]
#[ignore]
fn print_tightness() {
    // Power chord E2 + B2 + E3: difference tones below the low E are the "sludge".
    let mut chord = rage_test::guitar::pluck(82.4, 1.5, 0.0, SR, 1);
    for (f, seed) in [(123.5, 2), (164.8, 3)] {
        for (a, b) in chord.iter_mut().zip(rage_test::guitar::pluck(f, 1.5, 0.0, SR, seed)) {
            *a += b;
        }
    }
    let riff = rage_test::guitar::chug_riff(SR);
    for (name, gain) in [("lead", false), ("lead+gain", true)] {
        let c = Controls { lead: true, hi_gain: gain, drive: 7.0, ..Default::default() };
        let y = run_amp(&chord, &c);
        let y = &y[(0.3 * SR) as usize..];
        let sub = rage_test::rms(&lp(&lp(y, 60.0), 60.0)) / rage_test::rms(y);
        let r = run_amp(&riff, &c);
        let low = lp(&lp(&r, 200.0), 200.0);
        let env = lp(&low.iter().map(|v| v.abs()).collect::<Vec<_>>(), 30.0);
        let mean = env.iter().sum::<f32>() / env.len() as f32;
        let peak = env.iter().cloned().fold(0.0, f32::max);
        println!(
            "{name}: sub-IMD {:.3}  low-band punch (peak/mean) {:.2}  riff rms {:.3}",
            sub,
            peak / mean,
            rage_test::rms(&r)
        );
    }
}
