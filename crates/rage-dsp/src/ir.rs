//! Impulse-response loading: WAV decoding, resampling to the host rate, trimming and
//! normalisation, plus a built-in synthetic cabinet so amps sound right before any IR is loaded.

use crate::filters::Biquad;
use crate::oversample::bessel_i0;
use std::f64::consts::PI;
use std::path::Path;

/// Longest IR we keep, in seconds. Cab IRs are usually 20..200 ms; longer tails are room sound.
pub const MAX_IR_SECONDS: f32 = 0.5;

/// Load a WAV file as a mono IR at `target_sr`, trimmed and energy-normalised. Runs off the audio
/// thread. Stereo files are averaged to mono.
pub fn load_wav(path: &Path, target_sr: f32) -> Result<Vec<f32>, String> {
    let mut reader = hound::WavReader::open(path).map_err(|e| format!("Could not open IR: {e}"))?;
    let spec = reader.spec();
    let ch = spec.channels.max(1) as usize;
    let interleaved: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>(),
        hound::SampleFormat::Int => {
            let scale = 1.0 / (1i64 << (spec.bits_per_sample - 1)) as f32;
            reader.samples::<i32>().map(|s| s.map(|v| v as f32 * scale)).collect::<Result<_, _>>()
        }
    }
    .map_err(|e| format!("Could not read IR samples: {e}"))?;

    let mono: Vec<f32> = interleaved.chunks(ch).map(|f| f.iter().sum::<f32>() / ch as f32).collect();
    if mono.is_empty() {
        return Err("IR file is empty".into());
    }
    let resampled = resample(&mono, spec.sample_rate as f32, target_sr);
    Ok(prepare(resampled, target_sr))
}

/// Trim, cap length, fade the tail and normalise energy so different IRs play at similar loudness.
pub fn prepare(mut ir: Vec<f32>, sr: f32) -> Vec<f32> {
    let max_len = (MAX_IR_SECONDS * sr) as usize;
    ir.truncate(max_len);

    // Trim trailing near-silence (below -80 dB of the peak).
    let peak = ir.iter().fold(0.0f32, |a, &b| a.max(b.abs()));
    if peak <= 0.0 {
        return vec![1.0];
    }
    let floor = peak * 1e-4;
    let end = ir.iter().rposition(|v| v.abs() > floor).map_or(1, |i| i + 1);
    ir.truncate(end);

    // Short fade-out so a truncated tail does not click.
    let fade = (ir.len() / 20).min((0.005 * sr) as usize);
    let len = ir.len();
    for i in 0..fade {
        ir[len - 1 - i] *= i as f32 / fade as f32;
    }

    let energy: f32 = ir.iter().map(|v| v * v).sum::<f32>().sqrt();
    if energy > 0.0 {
        ir.iter_mut().for_each(|v| *v /= energy);
    }
    ir
}

/// Offline windowed-sinc resampler (high quality, not real-time).
pub fn resample(input: &[f32], from_sr: f32, to_sr: f32) -> Vec<f32> {
    if (from_sr - to_sr).abs() < 0.5 {
        return input.to_vec();
    }
    let ratio = to_sr as f64 / from_sr as f64;
    let out_len = ((input.len() as f64) * ratio).ceil() as usize;
    let cutoff = ratio.min(1.0) * 0.95;
    let half = 32.0 / cutoff.min(1.0);
    let beta = 8.0;
    let i0b = bessel_i0(beta);
    (0..out_len)
        .map(|i| {
            let t = i as f64 / ratio;
            let lo = (t - half).floor().max(0.0) as usize;
            let hi = ((t + half).ceil() as usize).min(input.len() - 1);
            let mut acc = 0.0;
            for (j, &x) in input.iter().enumerate().take(hi + 1).skip(lo) {
                let d = j as f64 - t;
                let r = d / half;
                if r.abs() >= 1.0 {
                    continue;
                }
                let arg = PI * d * cutoff;
                let sinc = if arg.abs() < 1e-9 { 1.0 } else { arg.sin() / arg };
                let w = bessel_i0(beta * (1.0 - r * r).sqrt()) / i0b;
                acc += x as f64 * sinc * cutoff * w;
            }
            acc as f32
        })
        .collect()
}

/// A built-in, original "virtual 4x12" voicing rendered as an IR at `sr`. It is a placeholder
/// that keeps amps usable until you load your own AI-generated IRs.
pub fn default_cab(sr: f32) -> Vec<f32> {
    let mut stages = [Biquad::default(); 7];
    stages[0].set_highpass(72.0, 0.9, sr);
    stages[1].set_peaking(115.0, 1.3, 4.5, sr); // cabinet thump
    stages[2].set_peaking(420.0, 0.9, -3.5, sr); // de-mud
    stages[3].set_peaking(2300.0, 1.4, 5.0, sr); // cone bite
    stages[4].set_peaking(3900.0, 3.0, -4.0, sr); // cone breakup notch
    stages[5].set_lowpass(5400.0, 0.75, sr);
    stages[6].set_lowpass(6500.0, 0.6, sr);

    let len = (0.08 * sr) as usize;
    let reflect = (0.00045 * sr) as usize; // back-panel reflection adds a little comb texture
    let mut ir = vec![0.0f32; len];
    for (i, v) in ir.iter_mut().enumerate() {
        let mut x = if i == 0 {
            1.0
        } else if i == reflect {
            0.18
        } else {
            0.0
        };
        for s in stages.iter_mut() {
            x = s.process(x);
        }
        *v = x;
    }
    prepare(ir, sr)
}

/// A built-in, original warm open-back "2x12" voicing for clean and jazz amps: soft lows,
/// rounded highs, no fizz.
pub fn default_cab_warm(sr: f32) -> Vec<f32> {
    let mut stages = [Biquad::default(); 6];
    stages[0].set_highpass(62.0, 0.7, sr);
    stages[1].set_peaking(140.0, 1.0, 2.0, sr); // open-back bloom
    stages[2].set_peaking(1250.0, 1.0, 2.0, sr); // vocal warmth
    stages[3].set_peaking(2800.0, 2.0, -2.5, sr); // tame the pick attack
    stages[4].set_lowpass(4300.0, 0.7, sr);
    stages[5].set_lowpass(5600.0, 0.6, sr);
    let len = (0.06 * sr) as usize;
    let reflect = (0.0012 * sr) as usize; // open back: a softer, later reflection
    let mut ir = vec![0.0f32; len];
    for (i, v) in ir.iter_mut().enumerate() {
        let mut x = if i == 0 {
            1.0
        } else if i == reflect {
            -0.12
        } else {
            0.0
        };
        for s in stages.iter_mut() {
            x = s.process(x);
        }
        *v = x;
    }
    prepare(ir, sr)
}

/// Render an IR from a filter recipe plus one early reflection (shared by the built-in voicings).
fn voiced(sr: f32, stages: &mut [Biquad], len_s: f32, reflect_s: f32, reflect_gain: f32) -> Vec<f32> {
    let len = (len_s * sr) as usize;
    let reflect = (reflect_s * sr).max(1.0) as usize;
    let mut ir = vec![0.0f32; len];
    for (i, v) in ir.iter_mut().enumerate() {
        let mut x = if i == 0 {
            1.0
        } else if i == reflect {
            reflect_gain
        } else {
            0.0
        };
        for s in stages.iter_mut() {
            x = s.process(x);
        }
        *v = x;
    }
    prepare(ir, sr)
}

/// A built-in, original boxy closed-back "1x12": tight lows, forward upper mids. Pairs well with a
/// 4x12 for a wide stereo blend.
pub fn default_cab_1x12(sr: f32) -> Vec<f32> {
    let mut st = [Biquad::default(); 6];
    st[0].set_highpass(95.0, 0.8, sr);
    st[1].set_peaking(180.0, 1.6, 3.0, sr); // box resonance
    st[2].set_peaking(900.0, 0.8, 2.5, sr); // honk
    st[3].set_peaking(1900.0, 1.2, 3.5, sr); // presence
    st[4].set_lowpass(4800.0, 0.8, sr);
    st[5].set_lowpass(6200.0, 0.6, sr);
    voiced(sr, &mut st, 0.05, 0.0003, 0.22)
}

/// A built-in, original closed-back "2x12 combo": tight, punchy lows from the sealed box, a
/// forward upper-mid cone bite and a soft top. The default cab for combo amps.
pub fn default_cab_combo_2x12(sr: f32) -> Vec<f32> {
    let mut st = [Biquad::default(); 7];
    st[0].set_highpass(78.0, 0.85, sr);
    st[1].set_peaking(125.0, 1.4, 3.5, sr); // sealed-box thump
    st[2].set_peaking(380.0, 1.0, -2.5, sr); // de-box
    st[3].set_peaking(1100.0, 0.9, 1.5, sr); // body
    st[4].set_peaking(2400.0, 1.3, 4.0, sr); // cone bite
    st[5].set_peaking(4300.0, 3.0, -3.5, sr); // breakup notch
    st[6].set_lowpass(5600.0, 0.7, sr);
    voiced(sr, &mut st, 0.07, 0.0006, 0.15)
}

/// A built-in, original dark "4x12, mic off-axis": big low end, softened highs.
pub fn default_cab_dark(sr: f32) -> Vec<f32> {
    let mut st = [Biquad::default(); 6];
    st[0].set_highpass(65.0, 0.9, sr);
    st[1].set_peaking(100.0, 1.0, 5.0, sr); // thump
    st[2].set_peaking(600.0, 0.7, -3.0, sr); // scoop
    st[3].set_peaking(2600.0, 1.0, 1.5, sr);
    st[4].set_lowpass(3800.0, 0.7, sr);
    st[5].set_lowpass(5000.0, 0.6, sr);
    voiced(sr, &mut st, 0.09, 0.0008, -0.2)
}

/// A built-in, original tight closed-back "4x12" for modern rhythm tones: low end held in check
/// under 80 Hz, a focused thump, the 400 Hz box mud taken out, a forward 1.5-2.5 kHz cone voice and
/// a steep roll-off above 5 kHz so high gain stays smooth instead of fizzy.
pub fn default_cab_tight_4x12(sr: f32) -> Vec<f32> {
    let mut st = [Biquad::default(); 9];
    st[0].set_highpass(80.0, 0.8, sr);
    st[1].set_peaking(118.0, 1.5, 4.0, sr); // sealed-box thump
    st[2].set_peaking(400.0, 1.0, -4.0, sr); // de-mud
    st[3].set_peaking(1500.0, 1.0, 2.0, sr); // cone body
    st[4].set_peaking(2500.0, 1.6, 3.0, sr); // cone bite
    st[5].set_peaking(3700.0, 2.5, -5.0, sr); // breakup notch (the harsh "ice pick" zone)
    st[6].set_peaking(6000.0, 1.5, -4.0, sr); // fizz
    st[7].set_lowpass(5200.0, 0.75, sr);
    st[8].set_lowpass(7000.0, 0.6, sr);
    voiced(sr, &mut st, 0.08, 0.0005, 0.16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_cab_is_normalised() {
        let ir = default_cab(48000.0);
        let e: f32 = ir.iter().map(|v| v * v).sum();
        assert!((e - 1.0).abs() < 1e-3);
        let ir = default_cab_tight_4x12(44100.0);
        let e: f32 = ir.iter().map(|v| v * v).sum();
        assert!((e - 1.0).abs() < 1e-3);
    }

    #[test]
    fn resample_keeps_length_ratio_and_tone() {
        let sr_in = 44100.0;
        let sine: Vec<f32> = (0..4410).map(|i| (2.0 * std::f32::consts::PI * 440.0 * i as f32 / sr_in).sin()).collect();
        let out = resample(&sine, sr_in, 48000.0);
        assert_eq!(out.len(), 4800);
        let peak = out[1000..3800].iter().fold(0.0f32, |a, &b| a.max(b.abs()));
        assert!((peak - 1.0).abs() < 0.02, "peak {peak}");
    }

    #[test]
    fn loads_a_wav_file() {
        let dir = std::env::temp_dir().join("rage_ir_test.wav");
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 44100,
            bits_per_sample: 24,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(&dir, spec).unwrap();
        for i in 0..2000 {
            let v = ((1.0 - i as f32 / 2000.0) * 4_000_000.0 * if i % 2 == 0 { 1.0 } else { -0.5 }) as i32;
            w.write_sample(v).unwrap();
            w.write_sample(v).unwrap();
        }
        w.finalize().unwrap();
        let ir = load_wav(&dir, 48000.0).unwrap();
        assert!(ir.len() > 2000);
        let e: f32 = ir.iter().map(|v| v * v).sum();
        assert!((e - 1.0).abs() < 1e-3);
    }
}
