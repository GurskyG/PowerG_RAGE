//! Standalone app: `cargo run -p x_hundred --release` (add `-- --help` for audio device options).
use nih_plug::prelude::*;

fn main() {
    nih_export_standalone::<x_hundred::XHundred>();
}
