# Making a new pedal or amp

## 1. Scaffold

```sh
cargo xtask new-pedal doom_fuzz "Doom Fuzz"
```

This copies `templates/pedal` to `plugins/doom_fuzz/`, fills in the names and a unique VST3 id,
and registers the crate in `Cargo.toml` and `bundler.toml`. You get:

- `src/lib.rs`: parameters and DSP. The sound lives in `Channel::process_sample`.
- `src/editor.rs`: the UI. Colours, logo text, knob positions.
- `src/main.rs`: the standalone app.

## 2. Hear it and see it

```sh
cargo run -p doom_fuzz --release          # standalone app with your audio interface
cargo test -p doom_fuzz                   # renders a synthetic riff and checks levels
cargo xtask bundle doom_fuzz --release    # VST3 + CLAP in target/bundled/
```

## 3. Vibe code it

Open the repo in Claude Code and describe what you want, for example:

> Make Doom Fuzz a gated octave fuzz. Add a "Sludge" knob that blends in a sub-octave, and make
> the enclosure toxic green with a melting skull logo.

Claude follows the rules in `CLAUDE.md` (real-time safety, original designs, stable parameter
ids) and can reuse everything in `rage-dsp` and `rage-ui`.

## Building blocks you can reuse

| `rage_dsp` | |
|---|---|
| `Biquad` | low/high-pass, band-pass, peaking, shelves |
| `OnePole`, `DcBlocker` | cheap filters |
| `shaper::{soft_clip, diode_asym, triode, rounded_hard_clip}` | clipping curves |
| `Oversampler` | wrap any clipping in `os.process(x, \|s\| ...)` to avoid aliasing |
| `NoiseGate` | keyed gate with hysteresis |
| `DelayLine`, `Lfo` | interpolated delay lines and modulation for delays, chorus, flanger |
| `Phaser` | multi-stage all-pass phaser with feedback |
| `SampleTap`, `pan_gains` | lock-free audio-to-UI sample feed (for analysers), constant-power pan |
| `Fdn` | stereo reverb tank |
| `cab::new` / `Convolver` | IR loading and convolution |

| `rage_ui` | |
|---|---|
| `modern::{RingKnob, PillSwitch, PowerButton, button, meter_h}` | the modern controls (use these) |
| `modern::{RAGE, VELVET, Palette, pedal_shell, card, section_label}` | palettes and layout pieces |
| `luxe::{LUXE, with_accent, faceplate, nameplate, screen, glass, recess, section}` | the premium Luxe series look |
| `luxe::{LedButton, XyNode, Analyzer, freq_grid, readout, meter_v}` | latching LED buttons, draggable graph nodes, spectrum analyser |
| `widgets::Knob` | `.style(Pedal \| ChickenHead \| Mini \| Cream)`, `.accent(color)` |
| `widgets::Footswitch`, `widgets::ToggleSwitch` | stomp switch, two-way toggle |
| `widgets::{led, jewel, meter, plate_button}` | LEDs, pilot lamp, level meter, button |
| `paint::{pedal_enclosure, amp_head, grille, glow_text, claw_marks, radial_glow, ...}` | backgrounds and art |
| `theme` | colours and fonts (`theme::logo(size)` metal, `theme::script(size)` jazzy script) |
| `cab_rack` | the IR cab unit every amp shares |
