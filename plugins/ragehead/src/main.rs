//! Standalone app: `cargo run -p ragehead --release` (add `-- --help` for audio device options).
use nih_plug::prelude::*;

fn main() {
    nih_export_standalone::<ragehead::Ragehead>();
}
