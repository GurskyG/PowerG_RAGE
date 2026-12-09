//! Run a plugin offline, without a DAW, for tests and demo renders.
//!
//! ```ignore
//! let mut plugin = MyPedal::default();
//! let input = rage_test::guitar::chug_riff(48000.0);
//! let out = rage_test::render(&mut plugin, &input, 1, 48000.0);
//! rage_test::assert_sane(&out);
//! ```

use nih_plug::prelude::*;
use std::num::NonZeroU32;
use std::path::Path;

pub mod guitar;

struct MockInit;

impl<P: Plugin> InitContext<P> for MockInit {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute(&self, _task: P::BackgroundTask) {}
    fn set_latency_samples(&self, _samples: u32) {}
    fn set_current_voice_capacity(&self, _capacity: u32) {}
}

struct MockProcess;

impl<P: Plugin> ProcessContext<P> for MockProcess {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute_background(&self, _task: P::BackgroundTask) {}
    fn execute_gui(&self, _task: P::BackgroundTask) {}
    fn transport(&self) -> &Transport {
        unimplemented!("the offline harness has no transport")
    }
    fn next_event(&mut self) -> Option<PluginNoteEvent<P>> {
        None
    }
    fn send_event(&mut self, _event: PluginNoteEvent<P>) {}
    fn set_latency_samples(&self, _samples: u32) {}
    fn set_current_voice_capacity(&self, _capacity: u32) {}
}

/// Run `plugin` over a mono `input`, returning `out_channels` channels of output. Uses the first
/// layout in `P::AUDIO_IO_LAYOUTS` whose output channel count matches. Processes in 256-sample
/// blocks like a typical DAW. Call the parameter smoothers' reset yourself beforehand if you
/// changed parameter values (see `reset_smoother`).
pub fn render<P: Plugin>(plugin: &mut P, input: &[f32], out_channels: usize, sample_rate: f32) -> Vec<Vec<f32>> {
    let layout = *P::AUDIO_IO_LAYOUTS
        .iter()
        .find(|l| l.main_output_channels == NonZeroU32::new(out_channels as u32))
        .expect("no layout with that many output channels");
    let in_ch = layout.main_input_channels.map_or(0, |c| c.get() as usize);
    let block = 256;
    let config = BufferConfig {
        sample_rate,
        min_buffer_size: None,
        max_buffer_size: block as u32,
        process_mode: ProcessMode::Offline,
    };
    assert!(plugin.initialize(&layout, &config, &mut MockInit), "initialize() failed");
    plugin.reset();

    let mut out = vec![Vec::with_capacity(input.len()); out_channels];
    let mut chans = vec![vec![0.0f32; block]; out_channels];
    let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
    for chunk in input.chunks(block) {
        let n = chunk.len();
        for (c, ch) in chans.iter_mut().enumerate() {
            if c < in_ch {
                ch[..n].copy_from_slice(chunk);
            } else {
                ch[..n].fill(0.0);
            }
        }
        let mut buffer = Buffer::default();
        unsafe {
            buffer.set_slices(n, |slices| {
                slices.clear();
                for ch in chans.iter_mut() {
                    // SAFETY: the slices live as long as `chans`, which outlives `buffer`.
                    let s: &mut [f32] = &mut ch[..n];
                    slices.push(&mut *(s as *mut [f32]));
                }
            });
        }
        plugin.process(&mut buffer, &mut aux, &mut MockProcess);
        for (c, ch) in chans.iter().enumerate() {
            out[c].extend_from_slice(&ch[..n]);
        }
    }
    out
}

/// Reset a parameter's smoother to its current value (what the host wrapper does on load).
pub fn reset_smoother(param: &FloatParam, sample_rate: f32) {
    param.smoothed.reset(param.value());
    let _ = sample_rate;
}

/// Peak absolute value.
pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |a, &b| a.max(b.abs()))
}

/// RMS level.
pub fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// No NaN/inf, no runaway levels.
pub fn assert_sane(channels: &[Vec<f32>]) {
    for ch in channels {
        assert!(ch.iter().all(|v| v.is_finite()), "output contains NaN or infinity");
        assert!(peak(ch) < 4.0, "output peak {} is way too hot", peak(ch));
    }
}

/// Write channels to a 32-bit float WAV.
pub fn write_wav(path: &Path, channels: &[Vec<f32>], sample_rate: f32) {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    let spec = hound::WavSpec {
        channels: channels.len() as u16,
        sample_rate: sample_rate as u32,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for i in 0..channels[0].len() {
        for ch in channels {
            w.write_sample(ch[i]).unwrap();
        }
    }
    w.finalize().unwrap();
}
