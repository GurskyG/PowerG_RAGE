//! A synthetic electric guitar (Karplus-Strong with pickup filtering) for tests and demo renders.
//! It is no substitute for a real DI recording, but it exercises gain stages realistically.

/// One plucked string note: `freq` Hz for `dur` seconds. `mute` 0..1 shortens the decay like a
/// palm mute.
pub fn pluck(freq: f32, dur: f32, mute: f32, sr: f32, seed: u32) -> Vec<f32> {
    let period = (sr / freq).round().max(2.0) as usize;
    let mut rng = seed.wrapping_mul(2654435761).max(1);
    let mut line: Vec<f32> = (0..period)
        .map(|_| {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            (rng as f32 / u32::MAX as f32) * 2.0 - 1.0
        })
        .collect();
    // Pick brightness: soften the excitation a bit.
    for i in 1..period {
        line[i] = 0.6 * line[i] + 0.4 * line[i - 1];
    }
    let damp = 0.996 - 0.03 * mute.clamp(0.0, 1.0);
    let n = (dur * sr) as usize;
    let mut out = Vec::with_capacity(n);
    let mut idx = 0;
    for _ in 0..n {
        let next = (idx + 1) % period;
        let v = line[idx];
        line[idx] = damp * 0.5 * (line[idx] + line[next]);
        out.push(v * 0.25);
        idx = next;
    }
    out
}

/// Mix a note into `buf` at `start` seconds. Notes are a two-string power chord when `fifth`.
#[allow(clippy::too_many_arguments)]
fn add(buf: &mut [f32], start: f32, midi: f32, dur: f32, mute: f32, fifth: bool, sr: f32, seed: u32) {
    let f = 440.0 * 2f32.powf((midi - 69.0) / 12.0);
    let s = (start * sr) as usize;
    let mut notes = vec![pluck(f, dur, mute, sr, seed)];
    if fifth {
        notes.push(pluck(f * 1.4983, dur, mute, sr, seed ^ 0x9e37));
    }
    for note in notes {
        for (i, v) in note.into_iter().enumerate() {
            if let Some(o) = buf.get_mut(s + i) {
                *o += v;
            }
        }
    }
}

/// About four seconds of palm-muted low-E chugs with power-chord accents and a ringing chord at
/// the end, at DI level (peaks around -12 dBFS).
pub fn chug_riff(sr: f32) -> Vec<f32> {
    let mut buf = vec![0.0; (4.5 * sr) as usize];
    let e = 40.0; // low E2
    let eighth = 0.15;
    let pattern: [(f32, bool, bool); 16] = [
        (e, false, true),
        (e, false, true),
        (e, false, true),
        (e + 3.0, true, false),
        (e, false, true),
        (e, false, true),
        (e + 5.0, true, false),
        (e, false, true),
        (e, false, true),
        (e, false, true),
        (e, false, true),
        (e + 6.0, true, false),
        (e, false, true),
        (e + 5.0, true, false),
        (e + 3.0, true, false),
        (e, false, true),
    ];
    for (i, (note, chord, muted)) in pattern.iter().enumerate() {
        let dur = if *muted { eighth * 0.9 } else { eighth * 1.8 };
        add(&mut buf, i as f32 * eighth, *note, dur, if *muted { 1.0 } else { 0.2 }, *chord, sr, i as u32 + 1);
    }
    add(&mut buf, 16.0 * eighth + 0.05, e, 2.0, 0.0, true, sr, 99);
    buf
}

/// About seven seconds of soft strummed jazz voicings (ii-V-I: Dm9, G13, Cmaj9, A7#5) at DI level,
/// for clean amps, delays and reverbs.
pub fn jazz_chords(sr: f32) -> Vec<f32> {
    let mut buf = vec![0.0; (7.5 * sr) as usize];
    let chords: [&[f32]; 4] = [
        &[50.0, 53.0, 57.0, 60.0, 64.0], // Dm9: D F A C E
        &[43.0, 53.0, 59.0, 64.0],       // G13 shell: G F B E
        &[48.0, 52.0, 59.0, 62.0],       // Cmaj9: C E B D
        &[45.0, 55.0, 61.0, 65.0],       // A7#5: A G C# F
    ];
    for (c, chord) in chords.iter().enumerate() {
        let start = c as f32 * 1.6;
        for (i, &note) in chord.iter().enumerate() {
            // Gentle downstroke: each string 18 ms later, a bit quieter.
            let f = 440.0 * 2f32.powf((note - 69.0) / 12.0);
            let s = ((start + i as f32 * 0.018) * sr) as usize;
            let tone = pluck(f, 2.4, 0.0, sr, (c * 10 + i) as u32 + 7);
            for (k, v) in tone.into_iter().enumerate() {
                if let Some(o) = buf.get_mut(s + k) {
                    *o += v * 0.7;
                }
            }
        }
    }
    // Neck pickup: roll off the top end.
    let a = (-2.0 * std::f32::consts::PI * 2500.0 / sr).exp();
    let mut z = 0.0;
    for v in buf.iter_mut() {
        z = *v + a * (z - *v);
        *v = z;
    }
    buf
}
