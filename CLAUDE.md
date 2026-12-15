# PowerG RAGE: notes for Claude Code

Rust guitar plugins (VST3 + CLAP via NIH-plug, egui UIs). One Cargo workspace, one crate per
pedal/amp under `plugins/`, shared code in `crates/`.

## Commands

- Test everything: `cargo test --workspace`
- Bundle: `cargo xtask bundle -p <crate> --release` (output in `target/bundled/`)
- Standalone: `cargo run -p <crate> --release`
- New pedal: `cargo xtask new-pedal <crate_name> "<Display Name>"`
- Demo WAVs: `RAGE_DEMO=1 cargo test -p ragehead demo` (writes `target/demo/*.wav`)

## Rules

- **Real-time safety.** Nothing inside `process()` may allocate, lock, do I/O or free memory.
  Debug builds enable `assert_process_allocs`, which panics on allocation in `process()`. Reserve
  buffers in `Default`/`initialize()`. Hand heavy work (IR loading) to another thread and swap the
  result in through a channel, as `rage_dsp::cab` does.
- **Original designs only.** Pedals, amps, names, logos and artwork must be our own. Don't copy or
  name real products, brands or their trade dress.
- **Stable ids.** Never change a parameter's `#[id = "..."]`, a `CLAP_ID` or a `VST3_CLASS_ID`
  after release: saved DAW projects depend on them. Each plugin's `VST3_CLASS_ID` is unique.
- **Oversample non-linear stages** with `rage_dsp::Oversampler`, and report total latency with
  `context.set_latency_samples()` in `initialize()`.
- **Smooth parameters** that change gain or filters (`.with_smoother(...)`) to avoid zipper noise.
- **Gain staging:** a DI riff (`rage_test::guitar::chug_riff`) should come out with peaks under
  about 0.8 and RMS above 0.02. Each plugin has a test asserting this; keep it passing.
- **Look:** the modern design kit in `rage_ui::modern` (flat cards, `RingKnob`, `PillSwitch`,
  `PowerButton`, `meter_h`). Families are palettes: `modern::RAGE` (black/red, Metal Mania logo via
  `theme::logo`) and `modern::VELVET` (smoky blue + cream, Pacifico script via `theme::script`).
  The premium **Luxe** series (`rage_ui::luxe`: `LUXE` palette or `luxe::with_accent`,
  `faceplate`, `nameplate`, `screen` + `glass`, `recess`, `LedButton`, `XyNode`, `Analyzer`,
  `RingKnob::knurl(true).ticks(11)`) is for studio-grade units: Mirage, Contrail, Prism, Quadrant.
  New plugins use one of them unless asked otherwise. Pedals start with `modern::pedal_shell`;
  amps use the shared `rage_ui::cab_rack`. The older skeuomorphic widgets (`widgets::Knob`,
  `Footswitch`, enclosures) are kept for retro designs only.
- **UI:** fixed-size canvas, everything placed with `rage_ui::place(ui, center, size, widget)` and
  painted with `rage_ui::paint`. Reuse `rage_ui` widgets so all plugins look like one family. Put
  new reusable widgets in `rage-ui`, not in a plugin.
- Shared DSP goes in `rage-dsp` with unit tests; keep it free of NIH-plug types.

## Layout

```
crates/rage-dsp    filters, shapers, oversampler, gate, delay line + LFO, phaser, FDN reverb, pitch (YIN),
                   convolver, IR loading, cab hot-swap, SampleTap (audio -> UI), pan_gains
crates/rage-ui     theme (fonts/colours), widgets (Knob, Footswitch, ToggleSwitch, LEDs), paint, tuner,
                   cab_rack (shared amp cab unit)
crates/rage-test   offline harness: render(plugin, input, channels, sr), synthetic guitar
plugins/*          one plugin per crate: lib.rs (params + DSP), editor.rs (UI), main.rs (standalone)
templates/pedal    source for `cargo xtask new-pedal` ({{placeholders}} are filled in)
```

Linux builds need `libwayland-dev` and the X11/ALSA/JACK dev packages listed in README.md.
