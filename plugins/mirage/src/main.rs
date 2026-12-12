//! Standalone app: `cargo run -p mirage --release`
use nih_plug::prelude::*;

fn main() {
    nih_export_standalone::<mirage::Mirage>();
}
