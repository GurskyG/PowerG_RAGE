# PowerG RAGE

Very METAL chugga-chugga amps, pedals, IR cabs and other guitar plugins, written in Rust.

Every amp and pedal is its own **VST3 + CLAP** plugin, so you can chain and route them freely in
Reaper, Cubase, Ardour, Audacity, Bitwig and friends, on Windows, macOS and Linux. All designs are
original.

### RAGE family (high gain)

| Razorback (tight overdrive) | Ragehead (3-stage high-gain head + IR cab) |
|---|---|
| ![Razorback](docs/images/razorback.png) | ![Ragehead](docs/images/ragehead.png) |

**Obelisk** (one-knob high-gain amp + tuner)

![Obelisk](docs/images/obelisk.png)

### Velvet family (warm cleans, smoky blue and cream)

![Velvet Lounge](docs/images/velvet_lounge.png)

| Smoke Rings (analog delay) | After Hours (reverb) |
|---|---|
| ![Smoke Rings](docs/images/smoke_rings.png) | ![After Hours](docs/images/after_hours.png) |

### Luxe series (studio grade: graphite, champagne gold, glass displays)

| Mirage (stereo delay + phaser) | Contrail (stereo flanger) |
|---|---|
| ![Mirage](docs/images/mirage.png) | ![Contrail](docs/images/contrail.png) |

![Prism](docs/images/prism.png)

![Quadrant](docs/images/quadrant.png)

### X-Hundred (2x12 tube combo model)

| Front | Rear (switches, footswitch, IR loader) |
|---|---|
| ![X-Hundred front](docs/images/x_hundred.png) | ![X-Hundred rear](docs/images/x_hundred_rear.png) |

## What's in the box

| Plugin | What it does |
|---|---|
| **Razorback** | Tight overdrive to push a high-gain amp. Drive, Tone, Level, Tight (pre-clip bass cut), SMOOTH/RAZOR clipping, stomp switch. |
| **Ragehead** | Three-stage high-gain amp head. Gate, Gain, Bass, Middle, Treble, Presence, Depth, Master, CRUNCH/RAGE channel, plus a built-in cab section that loads your own IR WAVs (with ◀ ▶ buttons to step through a folder of IRs). |
| **Obelisk** | One-knob modern high-gain amp. A single GAIN knob turns a whole voiced rig (a mid-hump boost pedal into a 4-stage preamp, scooped tone stack, push-pull power amp and a tight 4x12), level-matched from crunch to lead, with a scratch marking the rhythm sweet spot. Plus a noise gate, a built-in tuner and the IR cab section (cab off to use your own IRs). |
| **Velvet Lounge** | Warm clean amp for jazz and smooth cleans. Volume, Bright switch, Bass, Middle, Treble, Warmth (rolls off the highs and gently squashes the power tubes), Master, and the same IR cab section with a warm open-back built-in cab. |
| **Smoke Rings** | Analog-style delay. Time (30 ms to 1 s, glides in pitch when you turn it), Repeats (runs away into saturated oscillation near max), Mix, Tone (darker repeats), Wobble (tape-ish drift). Repeats ring out when you bypass it. |
| **After Hours** | Lush stereo reverb. Decay (0.3 to 12 s), Size, Mix, Tone, Pre-delay. A mono guitar comes out as a wide stereo tail. |
| **Mirage** | Premium stereo delay with a phaser built into the repeats. Time (20 ms to 2 s), Feedback, Tone, Mod, Mix, Ping-Pong; phaser Rate, Depth, Resonance and on/off. Only the echoes are phased, your dry signal stays clean. Trails ring out on bypass. |
| **Contrail** | Stereo flanger. Rate, Depth, Manual (start of the sweep), Regen (-95 to +95 %, negative for the hollow flavour), Mix (noon = deepest notches, full = vibrato), Width (stereo LFO offset). Live comb-filter display. |
| **Prism** | Five-band parametric EQ: low shelf, three peaking bands with Q, high shelf, ±15 dB each, plus output. Drag the band nodes on the display; live spectrum analyser behind the curve. |
| **Quadrant** | Four-slot stereo IR loader. Each slot: its own IR (load, ◀ ▶ browse, built-in), Level, Pan, Delay (0 to 35 ms), Low Cut (20 to 500 Hz), High Cut (2 to 20 kHz), polarity flip, on/off. A "stage" view shows where each cab sits. Four built-in voicings so it sounds good before you load your own IRs. |
| **X-Hundred** | Two-channel 100 W tube combo (2x12) with every panel control working. Rhythm (Bright), Drive (Gain switch), Lead, channel switch, Master (FS Boost mode), active Bass, Mid, Treble, Presence, Reverb, 5-band graphic EQ (80/150/500/1.5K/3K, ±18 dB) assignable to Lead or Rhythm, Operate/Standby (built-in 2x12 IR on/off) and Power. Rear: speaker ohms, 100/50/25 W, 6L6/EL34 bias, the FS44L footswitch (channel, reverb, boost/mute) and an IR loader. See [plugins/x_hundred](plugins/x_hundred/README.md). |

Under the hood: 4x oversampled clipping stages (no fizzy aliasing), a keyed noise gate, and
low-latency partitioned FFT convolution for cab IRs.

## Download a build

Every push builds the plugins on GitHub Actions for Windows, macOS (Intel + Apple Silicon) and
Linux. Open the repo's **Actions** tab, pick the latest green run, and download the
`PowerG-RAGE-<your OS>` artifact. Then copy the plugins into your plugin folder:

| OS | VST3 | CLAP |
|---|---|---|
| Windows | `C:\Program Files\Common Files\VST3` | `C:\Program Files\Common Files\CLAP` |
| macOS | `~/Library/Audio/Plug-Ins/VST3` | `~/Library/Audio/Plug-Ins/CLAP` |
| Linux | `~/.vst3` | `~/.clap` |

macOS builds are not code-signed yet. After copying, run
`xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/VST3/PowerG*.vst3` (and the same for CLAP)
so the DAW is allowed to load them.

Which format to use: **Reaper** and **Bitwig** load both (prefer CLAP). **Cubase**, **Ardour** and
**Audacity** use VST3.

## Build it yourself

1. Install Rust: <https://rustup.rs>
2. Linux only, install the system libraries:
   ```sh
   sudo apt install libasound2-dev libgl-dev libjack-dev libx11-xcb-dev libxcb1-dev libxcb-dri2-0-dev \
     libxcb-icccm4-dev libxcursor-dev libxkbcommon-dev libxcb-shape0-dev libxcb-xfixes0-dev libwayland-dev pkg-config
   ```
3. Build the bundles:
   ```sh
   cargo xtask bundle -p razorback -p ragehead -p velvet_lounge -p smoke_rings -p after_hours \
     -p mirage -p contrail -p prism -p quadrant -p x_hundred -p obelisk --release
   ```
   The `.vst3` and `.clap` bundles land in `target/bundled/`.
4. Or try a plugin without a DAW (standalone app with your audio interface):
   ```sh
   cargo run -p ragehead --release -- --help
   ```

## Big stereo: two different amps from one guitar (Reaper + Scarlett Solo)

1. In Reaper, open **Options → Preferences → Audio → Device**. On Windows pick the
   **ASIO** driver "Focusrite USB ASIO"; on macOS pick the Scarlett. Use a buffer of 64 or 128
   samples for low latency.
2. Make a track called **DI**. Set its input to **Mono → Input 1**, arm it and turn on record
   monitoring. In its routing (the **Route** button), untick **Master send**.
3. Make two tracks, **Amp L** and **Amp R**. From the DI track's Route window add a send to each.
   Pan **Amp L** hard left and **Amp R** hard right.
4. On **Amp L** add Razorback → Ragehead with one IR. On **Amp R** add Ragehead with different
   settings and a different IR (or a different amp later on).
5. Play. Both amps hear the same guitar, you get a huge stereo image, and when you record the DI
   track you can still change amps and IRs afterwards (re-amping for free).

## Cab IRs (your AI-generated ones)

Ragehead loads any mono or stereo **WAV** (16/24/32-bit int or 32-bit float, any sample rate; it
is resampled to the project rate). See [docs/IR_GUIDE.md](docs/IR_GUIDE.md) for the format tips.
The IR path is saved with your DAW project. Put a batch of IRs in one folder and use ◀ ▶ to
audition them quickly.

## Make your own pedal

```sh
cargo xtask new-pedal doom_fuzz "Doom Fuzz"
cargo run -p doom_fuzz --release
```

That creates `plugins/doom_fuzz/` with a working drive pedal, its own UI and a test, and adds it
to the workspace. Then describe the sound and look you want to Claude Code and iterate. See
[docs/NEW_PEDAL.md](docs/NEW_PEDAL.md) and [CLAUDE.md](CLAUDE.md).

## Repository layout

```
crates/rage-dsp    shared DSP: filters, waveshapers, oversampling, noise gate, IR convolution
crates/rage-ui     shared look: modern + Luxe kits, knobs, switches, LEDs, glass displays, analyser
crates/rage-test   offline test harness + synthetic guitar for tests and demo renders
plugins/razorback      overdrive pedal
plugins/ragehead       high-gain amp head + cab
plugins/velvet_lounge  warm clean amp + cab
plugins/smoke_rings    analog-style delay
plugins/after_hours    reverb
plugins/mirage         stereo delay with built-in phaser
plugins/contrail       stereo flanger
plugins/prism          5-band parametric EQ + analyser
plugins/quadrant       4-slot stereo IR loader
plugins/x_hundred      2x12 two-channel tube combo + cab
plugins/obelisk        one-knob high-gain amp + tuner + cab
templates/pedal    template used by `cargo xtask new-pedal`
xtask              build helper (`cargo xtask bundle`, `cargo xtask new-pedal`)
```

Built with [NIH-plug](https://github.com/robbert-vdh/nih-plug) and [egui](https://github.com/emilk/egui).
Fonts: Metal Mania, Pacifico and Oswald (SIL Open Font License, see `crates/rage-ui/assets/fonts`).

## License

GPL-3.0-or-later (required by the VST3 bindings). See [LICENSE](LICENSE).
