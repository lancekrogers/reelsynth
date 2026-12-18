# Listening

These files are for judging the sound by ear. Nothing in the test suite can make that call.

```sh
just demos <dir>     # each engine at its starting sounds, the tape at each speed, style and edit
just listen <dir>    # each effect, each modulator, both samplers, the drums, the input engines, the sequencers, the tape keys and a mixdown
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
| `fx_bit-reducer.wav` | Gritty, with false tones that do not follow the notes | |
| `mod_value.wav` | The engine value it is set to move, swept slowly and evenly | |
| `mod_tremolo.wav` | The level pulsing steadily on every note | |
| `mod_velocity.wav` | Each note played soft, then hard. The hard one moves its value further | |
| `mod_follower.wav` | Each note opening bright and settling, as its envelope does | |
| `mod_randomiser.wav` | The engine's values jumping together, with each note and between them | |
| `mod_midi-controllers.wav` | Brighter and back as controller 1 goes up and down, then controller 2 changing the colour | |
| `follow_voice_opens_filter.wav` | Chords whose filter opens with each vowel of a made-up voice. The voice itself must not be heard | |
| `follow_voice_ducks_chords.wav` | The chords stepping back while the voice speaks, coming up between its vowels. Is the return too fast or too slow? | |
| `follow_sum_bends_pitch.wav` | Each note bent up by its own loudness, falling back as it fades. Musical, or only sour? | |
| `random_filter_glides.wav` | The filter wandering smoothly between random places | |
| `random_filter_falls.wav` | The filter thrown open or shut at random, falling back each time, without clicks | |
| `controllers_one_after_another.wav` | Four controllers in turn: the filter opens, the sound crosses left to right, bends up, and fades out | |

### Samplers

| File | Listen for | Verdict |
| --- | --- | --- |
| `sampler_0_source.wav` | A plucked string held on C4: what the synth sampler records | |
| `sampler_1_melody.wav` | The recording played on keys. It is in tune, C4 sounds exactly as recorded, and higher keys are shorter and brighter | |
| `drums_beat.wav` | Three slices of one recording played as kick, snare and hat. Each starts cleanly, with no clicks | |

### Drums

Made from generated hits.

| File | Listen for | Verdict |
| --- | --- | --- |
| `tone_first_kit.wav` | Every key of the two-tone drums' first kit, then a beat. Does each key earn its place, and does the kick have weight? | |
| `tone_low_kit.wav` | The low kit the same way: longer and deeper. Do the lowest keys blur together? | |
| `tone_tin_kit.wav` | The tin kit the same way: short and metallic. Is it too sharp? | |
| `tone_one_voice.wav` | Five waves at one pitch, then four pitch drops from slow to fast, then four amounts of cross modulation from clean to clanging | |
| `tone_kit_randomised.wav` | The first kit with each hit's pitch moved a little by chance. Livelier, or only out of tune? | |
| `slice_pan_and_stack.wav` | One hit four ways, twice: in stereo, stacked in the middle, then stacked on the left and on the right | |
| `slice_fade_and_direction.wav` | One hit five ways, twice: as recorded, faded out, faded in, backwards, backwards faded in. No clicks at the fades | |
| `shaper.wav` | Four hits, twice, under each of four settings of the hit shaper: as recorded, sharper and shorter, softer, with a long tail. Is each change clear, and does the long tail swell without pumping? | |

### Input engines

Their input is made up in code: a voice of five vowels, and plucked notes.

| File | Listen for | Verdict |
| --- | --- | --- |
| `input_0_voice.wav` | Five vowels from a made-up voice: what the vocoder is fed | |
| `vocoder_chords.wav` | Three chords speaking the vowels. Can the vowels be told apart, and do the breaths come through? | |
| `vocoder_noise_whisper.wav` | The vowels whispered by noise | |
| `vocoder_few_bands_low.wav` | Six bands with the colour moved down: a coarse, large robot | |
| `input_1_plucks.wav` | Plucked notes, hard and soft in turn: what the input processor is fed | |
| `processor_compressed.wav` | The plucks evened out, the soft ones nearly as loud as the hard, without pumping | |
| `processor_driven_dark.wav` | The plucks driven until they break up, the tone turned down | |

### Sequencers

| File | Listen for | Verdict |
| --- | --- | --- |
| `seq_arp_up_and_down.wav` | Two chords, each climbing two octaves and back in even sixteenths | |
| `seq_arp_swung_and_held.wav` | Three chords tapped once, each running on by itself, swung, with a rest every fourth step | |
| `seq_latch_drone.wav` | A chord that stays on with bass notes under it; it drops a tone at 5 s and is let go at 7.5 s | |
| `seq_loop_note_values.wav` | One loop in eighth-note triplets, then sixteenths from 4 s, the change landing on the beat | |
| `seq_pairs_join.wav` | A bass loop joined at 4 s by a second loop, which another replaces at 8 s: always in step | |
| `seq_pairs_fill.wav` | A swung beat with a fill at 3 s and 7 s, the beat coming back in step | |
| `seq_drawn_hills.wav` | Two hills, a level stretch that holds its note, and a run down; from 8 s four times as fast | |
| `seq_bounce_four_notes.wav` | Four notes tumbling, harder hits louder. Is it musical, or only a rattle? From 10 s they fall out | |
| `seq_bounce_still.wav` | Four notes bouncing quicker and softer until they rest, like a dropped ball | |

### Tape keys

| File | Listen for | Verdict |
| --- | --- | --- |
| `tape_chop.wav` | Eight bars; the last two beats of every second bar repeat: eighths, sixteenths, thirty-seconds, then quarters. Repeats in time, no clicks at the joins, and the tape back on the beat after each | |
| `tape_memories_blended.wav` | The tape, memory 1 (half speed, melody down), the tape, memory 2 (a little faster, less bass), both at once halfway between, and back. Does halfway sound like the middle? | |
| `tape_merge_drop.wav` | Two bars on four tracks, then the same bars merged onto one: the two must sound alike | |

### Mixdown

| File | Listen for | Verdict |
| --- | --- | --- |
| `mixdown.wav` | Four tracks (melody, bass, bell, drums) through the EQ, a master Reverb and some drive. The mix is balanced, and the drive holds the peaks without pumping | |

### From `just demos`

- **Engines**: each engine at each of its starting sounds, and each kit of the two-tone drums. Ask whether every sound is worth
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
