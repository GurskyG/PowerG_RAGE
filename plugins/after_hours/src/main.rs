//! Standalone app: `cargo run -p after_hours --release`
use nih_plug::prelude::*;

fn main() {
    nih_export_standalone::<after_hours::AfterHours>();
}
