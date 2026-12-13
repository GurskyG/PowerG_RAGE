# PowerG X-Hundred

Two-channel, 100 W, all-tube 2x12 combo model (Series IV layout). Every control works:

| Where | Controls |
|---|---|
| Front, channels | RHYTHM (+ BRIGHT switch), DRIVE (+ GAIN switch), LEAD (+ channel switch), MASTER (+ FS BOOST switch), red channel / master LEDs |
| Front, tone | BASS, MID, TREBLE (active, 5 = flat), PRESENCE (5-10 kHz), REVERB |
| Front, EQ | 5-band graphic EQ 80 / 150 / 500 / 1.5K / 3K, ±18 dB, LEAD / RHY assign switch |
| Front, right | OPERATE / STANDBY = built-in cab IR on / off (standby gives the flat line out), POWER |
| Rear | SPEAKER OHMS 4 / 8 / 16, RMS POWER 100 / 50 / 25 W, POWER TUBE BIAS 6L6 / EL34, cab IR loader |
| FS44L footswitch | CHANNEL, REVERB, BOOST / MUTE (map to MIDI in your DAW). LOOP is your DAW's insert chain. |

The tab under the grille flips between the front and the rear of the combo.

## Voicing status

`src/amp.rs` marks every value: `SCHEMATIC:` values are computed from the Series IV schematic
(rhythm V1 stage, bridged-T, bright op-amp network, lead V1 cathode bypass, HI GAIN shunt, lead
return network, master / reverb / volume pot loading, gyrator EQ centres). `VOICING:` values are
estimates because the schematic sheet leaves out the lead tube board (V12) and the active tone
and presence board.
