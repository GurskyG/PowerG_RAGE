# PowerG X-Hundred

Two-channel, 100 W, all-tube 2x12 combo model (Series IV layout). Every control works:

| Where | Controls |
|---|---|
| Front, channels | RHYTHM (+ BRIGHT switch), DRIVE (+ GAIN switch), LEAD (+ channel switch), MASTER (+ FS BOOST switch), red channel / master LEDs |
| Front, tone | BASS, MID, TREBLE (active, 5 = flat), PRESENCE (5-10 kHz), REVERB |
| Front, EQ | 5-band graphic EQ 80 / 240 / 750 / 2.2K / 5K, ±18 dB, on both channels, ON / OFF switch (the hardware's LEAD / RHY assign switch, changed on request) |
| Front, right | OPERATE / STANDBY = built-in cab IR on / off (standby gives the flat line out), POWER |
| Rear | SPEAKER OHMS 4 / 8 / 16, RMS POWER 100 / 50 / 25 W, POWER TUBE BIAS 6L6 / EL34, cab IR loader, noise gate threshold (not on the hardware; default -66 dB, fully left = off) |
| FS44L footswitch | CHANNEL, REVERB, BOOST / MUTE (map to MIDI in your DAW). LOOP is your DAW's insert chain. |

The tab under the grille flips between the front and the rear of the combo.

## Voicing status

`src/amp.rs` marks every value: `SCHEMATIC:` values are computed from the Series IV schematic
(rhythm V1 stage, bridged-T, bright op-amp network, lead V1 cathode bypass, HI GAIN shunt, lead
return network, master / reverb / volume pot loading). `VOICING:` values are
estimates because the schematic sheet leaves out the lead tube board (V12) and the active tone
and presence board.

## Photo-realistic UI

Unlike the other plugins, the X-Hundred's UI is drawn from pre-rendered images: the cabinet,
panels, grille and rear plate are backgrounds, and every knob (128-frame filmstrip), toggle, EQ
fader cap, LED and footswitch is a sprite with baked lighting and shadows. All of it is rendered
procedurally at 2x by `art/render.py` (Python with numpy, scipy and Pillow) into `assets/`, which
the plugin embeds. To change the art, edit the script and run:

```sh
python3 plugins/x_hundred/art/render.py            # everything
python3 plugins/x_hundred/art/render.py knob front # just some of it
```

The layout constants at the top of `render.py` match `src/editor.rs`; move a control in both.
The generic sprite widgets (`SpriteKnob`, `SpriteToggle`, `SpriteSlider`, `SpriteButton`,
`sprite::led`) live in `rage_ui::sprite`, so another plugin can use the same approach.
