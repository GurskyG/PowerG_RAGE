//! Standalone app: `cargo run -p obelisk --release` (add `-- --help` for audio device options).
use nih_plug::prelude::*;

fn main() {
    nih_export_standalone::<obelisk::Obelisk>();
}
