//! Standalone app: `cargo run -p prism --release`
use nih_plug::prelude::*;

fn main() {
    nih_export_standalone::<prism::Prism>();
}
