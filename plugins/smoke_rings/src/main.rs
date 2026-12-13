//! Standalone app: `cargo run -p smoke_rings --release`
use nih_plug::prelude::*;

fn main() {
    nih_export_standalone::<smoke_rings::SmokeRings>();
}
