# Cab IR guide

Ragehead's cab section convolves the amp's output with an impulse response (IR): a short WAV
recording of how a speaker cabinet + microphone colour the sound.

## What files work

- **WAV**, mono or stereo (stereo is folded to mono).
- 16, 24 or 32-bit integer, or 32-bit float.
- Any sample rate. The IR is resampled to the DAW's rate when it loads.
- Up to **500 ms** is kept. Typical cab IRs are 20 to 200 ms; anything longer is room sound.
- Trailing silence is trimmed and the IR is loudness-normalised, so different IRs play at similar
  volume.

## Tips for AI-generated IRs

- Start the IR with the main peak in the first millisecond. A pre-delay adds latency and makes
  two IRs on parallel tracks smear against each other.
- Export at 48 kHz, 24-bit or 32-bit float.
- A guitar cab rolls off steeply above about 5 to 7 kHz and below about 70 to 90 Hz. IRs that keep
  a lot of energy above 8 kHz sound fizzy with high gain.
- For big stereo, use two clearly different IRs on the left and right amp (for example one darker
  and one with more upper-mid bite) rather than two near-identical ones.
- Name files descriptively (`v30_sm57_cap_edge.wav`) and keep a batch in one folder: ◀ ▶ steps
  through the folder in alphabetical order.

## Built-in cab

With no IR loaded (or after **BUILT-IN**), Ragehead uses a synthetic "V4x12" voicing generated
in code (`rage_dsp::ir::default_cab`). It's a placeholder so the amp always sounds like an amp.
