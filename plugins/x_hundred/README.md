# PowerG X-Hundred

Two-channel, 100 W, all-tube head model. Every control of the hardware it is based on works:

| Section | Controls |
|---|---|
| Rhythm | Bright switch (strongest at low volume, like a bright cap), Volume |
| Lead | Drive, Gain switch (adds a gain stage), Volume |
| Channel | Rhythm / Lead switch (also the footswitch channel function) |
| Tone | Bass, Mid, Treble (active, 5 = flat), Presence (5-10 kHz) |
| Graphic EQ | 80 / 240 / 750 / 2.2k / 6.6k Hz, ±18 dB, Assign to Rhythm or Lead |
| Master | Reverb (spring), Master; FS Boost mode: master bypassed, knob sets a 0..+9 dB footswitch boost |
| Footswitch | Channel, Reverb (cuts the send only, tail rings out), Boost/Mute |
| Power | Operate / Standby |
| Rear panel | Output power 100 / 50 / 25 W, power tubes 6L6 / EL34, speaker load 4 / 8 / 16 Ω |
| Plugin extras | IR cab loader (cab off = line out), Output trim |

Not modelled: the series effects loop and its level switch (use your DAW's inserts), the
mains power switch (use the DAW bypass).

## Voicing status

The topology follows the owner's manual. Filter corners and stage gains marked `VOICING:` in
`src/amp.rs` are estimates until they are recomputed from the schematic.
