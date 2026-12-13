//! Thread-safe cabinet IR slot: load WAVs on a helper thread, hot-swap them on the audio thread
//! without allocating, locking or freeing memory there.
//!
//! ```ignore
//! let (engine, loader) = rage_dsp::cab::new(48000.0);
//! // GUI thread:   loader.load(path)
//! // Audio thread: engine.poll(); let y = engine.process(x);
//! ```

use crate::ir;
use crate::Convolver;
use crossbeam_channel::{bounded, Receiver, Sender};
use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

/// What the UI shows about the current IR.
#[derive(Clone, Debug, Default)]
pub struct CabStatus {
    /// Full path of the loaded file, empty for the built-in cab.
    pub path: String,
    /// Short name for display.
    pub name: String,
    /// Set when the last load failed.
    pub error: Option<String>,
    pub loading: bool,
}

/// Audio-thread side.
pub struct CabEngine {
    conv: Box<Convolver>,
    rx: Receiver<Box<Convolver>>,
    trash: Sender<Box<Convolver>>,
}

/// GUI / helper-thread side. Cheap to clone via `Arc`.
pub struct CabLoader {
    sample_rate: AtomicU32,
    tx: Sender<Box<Convolver>>,
    trash: Receiver<Box<Convolver>>,
    status: Mutex<CabStatus>,
    default_ir: fn(f32) -> Vec<f32>,
    default_name: &'static str,
}

/// Create a connected engine + loader pair, starting with the built-in high-gain 4x12 cab.
pub fn new(sample_rate: f32) -> (CabEngine, Arc<CabLoader>) {
    new_with_default(sample_rate, ir::default_cab, "Built-in V4x12")
}

/// Like [`new`], with your own built-in IR generator and its display name.
pub fn new_with_default(
    sample_rate: f32,
    default_ir: fn(f32) -> Vec<f32>,
    default_name: &'static str,
) -> (CabEngine, Arc<CabLoader>) {
    let (tx, rx) = bounded(4);
    let (trash_tx, trash_rx) = bounded(8);
    let engine = CabEngine { conv: Box::new(Convolver::new(&default_ir(sample_rate))), rx, trash: trash_tx };
    let loader = Arc::new(CabLoader {
        sample_rate: AtomicU32::new(sample_rate.to_bits()),
        tx,
        trash: trash_rx,
        status: Mutex::new(CabStatus { name: default_name.into(), ..Default::default() }),
        default_ir,
        default_name,
    });
    (engine, loader)
}

impl CabEngine {
    /// Pick up a newly loaded IR, if any. Call once per audio block.
    #[inline]
    pub fn poll(&mut self) {
        while let Ok(mut new) = self.rx.try_recv() {
            std::mem::swap(&mut self.conv, &mut new);
            // Hand the old one back so it is freed off the audio thread. If the trash is full we
            // keep swapping into it later; a full trash only happens with very rapid reloads.
            let _ = self.trash.try_send(new);
        }
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        self.conv.process(x)
    }

    pub fn latency(&self) -> u32 {
        Convolver::BLOCK as u32
    }

    pub fn reset(&mut self) {
        self.conv.reset();
    }

    /// Synchronously (re)build for a new sample rate. Only call from non-real-time callbacks such
    /// as `initialize()`.
    pub fn rebuild(&mut self, loader: &CabLoader, sample_rate: f32) {
        // Drop anything stale that was queued at the old rate.
        while self.rx.try_recv().is_ok() {}
        loader.sample_rate.store(sample_rate.to_bits(), Ordering::Relaxed);
        let path = loader.status().path;
        let samples = if path.is_empty() {
            (loader.default_ir)(sample_rate)
        } else {
            match ir::load_wav(Path::new(&path), sample_rate) {
                Ok(s) => s,
                Err(e) => {
                    loader.status.lock().error = Some(e);
                    (loader.default_ir)(sample_rate)
                }
            }
        };
        *self.conv = Convolver::new(&samples);
    }
}

impl CabLoader {
    pub fn status(&self) -> CabStatus {
        self.status.lock().clone()
    }

    pub fn sample_rate(&self) -> f32 {
        f32::from_bits(self.sample_rate.load(Ordering::Relaxed))
    }

    /// Remember a path without loading it (used when restoring a saved session before
    /// `initialize()` runs).
    pub fn set_path(&self, path: &str) {
        let mut s = self.status.lock();
        s.path = path.to_string();
        s.name = display_name(path, self.default_name);
    }

    /// Load a WAV in the background. An empty path loads the built-in cab.
    pub fn load(self: &Arc<Self>, path: PathBuf) {
        while self.trash.try_recv().is_ok() {}
        self.status.lock().loading = true;
        let this = Arc::clone(self);
        std::thread::spawn(move || {
            let sr = this.sample_rate();
            let path_str = path.to_string_lossy().to_string();
            let result = if path_str.is_empty() { Ok((this.default_ir)(sr)) } else { ir::load_wav(&path, sr) };
            let mut status = this.status.lock();
            status.loading = false;
            match result {
                Ok(samples) => {
                    let _ = this.tx.try_send(Box::new(Convolver::new(&samples)));
                    status.path = path_str.clone();
                    status.name = display_name(&path_str, this.default_name);
                    status.error = None;
                }
                Err(e) => status.error = Some(e),
            }
        });
    }

    /// Load the previous (-1) or next (+1) WAV in the current IR's folder. Great for auditioning a
    /// folder full of freshly generated IRs.
    pub fn step(self: &Arc<Self>, dir: i32) {
        let current = PathBuf::from(self.status().path);
        let Some(folder) = current.parent().filter(|p| !p.as_os_str().is_empty()) else { return };
        let Ok(entries) = std::fs::read_dir(folder) else { return };
        let mut wavs: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav")))
            .collect();
        if wavs.is_empty() {
            return;
        }
        wavs.sort();
        let idx = wavs.iter().position(|p| *p == current).unwrap_or(0) as i32;
        let next = (idx + dir).rem_euclid(wavs.len() as i32) as usize;
        self.load(wavs[next].clone());
    }
}

fn display_name(path: &str, default_name: &str) -> String {
    if path.is_empty() {
        return default_name.into();
    }
    Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| path.into())
}
