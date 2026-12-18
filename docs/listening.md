# Listening

These files are for judging the sound by ear. Nothing in the test suite can make that call.

```sh
just demos <dir>     # each engine at its starting sounds, the tape at each speed, style and edit
just listen <dir>    # each effect, each modulator, both samplers and a mixdown
```

Both render offline and open no device. Every file comes from the code the app plays through.
`just demos` also prints aliasing, CPU and tape measurements.

## What to listen for

### Effects and modulators

| File | Listen for | Verdict |
| --- | --- | --- |
| `fx_0_dry.wav` | The phrase with no effect or modulator: the reference for the files after it | |
| `fx_delay.wav` | Echoes at the starting time, fading, and the tail after the chord | |
| `fx_reverb.wav` | A room around the notes, and a tail of about two seconds after the chord | |
| `fx_low-pass-drive.wav` | Darker and thicker than the dry file, with grit on the chord | |
| `fx_gated-space.wav` | A large space a little behind the notes, with a long tail after the chord | |
| `fx_dynamic-low-pass.wav` | Dark between the notes, each one opening bright for a moment as it is struck | |
| `fx_coil-reverb.wav` | A bouncing, metallic ring after each note, each return a falling chirp | |
| `fx_feedback-plate.wav` | A small metallic body around each note, ringing on in a dense, pitched cluster | |
| `fx_dual-filter.wav` | A narrow, ringing band that opens upward on loud notes, a little distorted | |
| `fx_voice-codec.wav` | The phrase down a bad telephone line: thin and grainy, with data chirps under the notes | |
| `fx_sideband-delay.wav` | Repeats that climb, each further out of tune than the last | |
| `fx_phaser.wav` | Hollow notches sweeping slowly up and down through the notes, left and right apart | |
| `fx_bit-reducer.wav` | Gritty and dulled, with false tones that do not follow the notes | |
| `mod_value.wav` | The engine value it is set to move, swept slowly and evenly | |
| `mod_tremolo.wav` | The level pulsing steadily on every note | |
| `mod_velocity.wav` | Each note played soft, then hard. The hard one moves its value further | |

### Samplers

| File | Listen for | Verdict |
| --- | --- | --- |
| `sampler_0_source.wav` | A plucked string held on C4: what the synth sampler records | |
| `sampler_1_melody.wav` | The recording played on keys. It is in tune, C4 sounds exactly as recorded, and higher keys are shorter and brighter | |
| `drums_beat.wav` | Three slices of one recording played as kick, snare and hat. Each starts cleanly, with no clicks | |

### Mixdown

| File | Listen for | Verdict |
| --- | --- | --- |
| `mixdown.wav` | Four tracks (melody, bass, bell, drums) through the EQ, a master Reverb and some drive. The mix is balanced, and the drive holds the peaks without pumping | |

### From `just demos`

- **Engines**: each engine at each of its starting sounds. Ask whether every sound is worth
  keeping and whether its name fits.
- **Tape**:
  - normal, double and half speed, and reverse;
  - a record pass with the speed moving;
  - the tape styles;
  - an edit made with lift and drop.

  Ask whether speed changes sound like tape and whether the styles differ as their names say.

## After listening

Write a verdict for each file: keep, or change and what. Files that pass become golden
renders: short fixtures checked bit for bit, so a later change to a sound cannot go unnoticed.
No golden is stored before the verdict. A golden frozen now would lock in sounds that have not
been approved. `the_listening_set_sounds_stays_under_full_scale_and_renders_the_same_twice` checks
that the set renders the same every time, so goldens can be taken from it directly.
