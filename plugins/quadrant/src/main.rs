//! Standalone app: `cargo run -p quadrant --release`
use nih_plug::prelude::*;

fn main() {
    nih_export_standalone::<quadrant::Quadrant>();
}
