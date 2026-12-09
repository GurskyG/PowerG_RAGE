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
