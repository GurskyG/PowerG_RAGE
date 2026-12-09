//! Standalone app: `cargo run -p velvet_lounge --release`
use nih_plug::prelude::*;

fn main() {
    nih_export_standalone::<velvet_lounge::VelvetLounge>();
}
