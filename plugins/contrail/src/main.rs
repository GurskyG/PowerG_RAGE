//! Standalone app: `cargo run -p contrail --release`
use nih_plug::prelude::*;

fn main() {
    nih_export_standalone::<contrail::Contrail>();
}
