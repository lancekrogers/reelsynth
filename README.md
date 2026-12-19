<div align="center">

<img src="assets/logo.svg" alt="reelsynth" width="420">

**A four-track tape synthesizer you play on a laptop or a touchscreen: shape a sound with four colour encoders, record it onto tape, and mix it down.**

<p>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/Rust-2024%20edition-DEA584?logo=rust&amp;logoColor=white" alt="Rust, 2024 edition"></a>
  <a href="#install-and-build"><img src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS-555" alt="Platform: Linux and macOS"></a>
  <a href="https://github.com/Obedience-Corp/festival"><img src="https://img.shields.io/badge/built%20with-Festival-7c3aed.svg" alt="Built with Festival"></a>
</p>

<img src="assets/hero.gif" alt="Playing a tune, turning two encoders, then recording it onto the tape and playing it back with the reels turning" width="800">

<sub>Made offscreen by `just media`; the same take with its sound: [docs/media/hero.mp4](docs/media/hero.mp4)</sub>

</div>

## What it is

reelsynth is a synthesizer and a four-track tape machine in one window. You pick a sound, turn
four colour-coded encoders to shape it, and record what you play onto a stereo tape of four
tracks. The tape behaves like tape: change its speed and the pitch follows, play it backwards,
loop part of it, and edit by lifting, dropping, splitting and joining takes. A mixer and a master
section turn the four tracks into a stereo mixdown you can export as a WAV file.

The private build opens in a layout that follows a well-known hardware tape synth key for key
(see [For users of the hardware](#for-users-of-the-hardware)); the build for sale has its own
studio look. Both play the same instrument.

## Quick start (60 seconds)

1. Install Rust (stable) and [just](https://github.com/casey/just), then in this folder run
   `just run`.
2. Press the keys at the bottom (or A to K on the computer keyboard). You hear the first sound.
3. Drag any of the four colour encoders up or down, or scroll over it: the sound changes and
   the screen shows what moved.
4. The line at the top always says the next useful press. If it says there is no sound, open
   MENU (SHIFT then the speech-bubble key, or Tab), then Settings, and pick your output.

## Learn the panel

The first time the app opens, the display offers eight short lessons: **Start**, **All
lessons** or **Not now**. They are also the first row of MENU, and F12 opens them.

| | | |
| --- | --- | --- |
| <img src="assets/learn/offer.png" width="260" alt="The offer on the first launch"><br>**The offer** on the first launch; any press puts it away | <img src="assets/learn/step.png" width="260" alt="A lesson step"><br>**One sentence a step**, and the controls it needs pulse orange | <img src="assets/learn/wrong.png" width="260" alt="A press off the step"><br>**A press off the step** still does its job; the display says what it was and what the step needs |
| <img src="assets/learn/list.png" width="260" alt="The lessons"><br>**The lessons** in the order of the hardware guide's chapters | <img src="assets/learn/studio-step.png" width="260" alt="A step in the studio look"><br>**Both looks**: the same lessons on the studio panel | <img src="assets/learn/what.png" width="260" alt="What is this?"><br>**What is this?** Turn help on, then press anything: it is explained, not done |

| Lesson | Chapter | Steps |
| --- | --- | --- |
| 1. Play a sound and shape it | Synth | 5 |
| 2. Choose another sound and engine | Synth | 6 |
| 3. Record a first track | Tape | 7 |
| 4. Add a second track | Tape | 5 |
| 5. Tape tricks: speed, reverse, loop | Tape | 9 |
| 6. Lift, drop and split | Tape | 7 |
| 7. The mixer and master | Mixer | 8 |
| 8. Mix down and export | Output | 7 |

- Each step is one sentence on the line at the top, and the keys or encoders it needs pulse.
  The step is done when the app sees it happen (a take on the track, the tape looping, the
  mixdown stored), and the next one follows a moment later.
- Back, Skip step and Quit sit beside the sentence (Page Up, Page Down and F12 on the computer
  keyboard).
- Lessons run on a practice tape with fresh sounds and a fresh mix. Your own tape, sounds, mix
  and settings wait untouched and come back when the lesson ends or you quit; only the lessons
  you finished are remembered (MENU shows "2 of 8 done").
- **What is this?** Hold or tap the speech-bubble key (help, or the backtick key), then press
  any control: the display says what it does in the current mode, with SHIFT too if SHIFT is
  on, and nothing happens. Help again, or BACK, ends it.

## Record your first four tracks

<sub>Each picture is painted offscreen from the app itself (`just media`); the whole session with
its sound is [docs/media/first-song.mp4](docs/media/first-song.mp4).</sub>

1. Play a sound on the keys. The four encoders change it; T1 to T4 show its engine, envelope,
   effect and modulator.

   <img src="assets/steps/1-synth.png" alt="The synth screen" width="640">

2. Press the tape key (two reels), then T1 for track 1.

   <img src="assets/steps/2-tape.png" alt="Tape mode on track 1" width="640">

3. Press REC (the red dot). The display says ARMED - TRACK 1 in large letters, and PLAY pulses:
   it is the next key to press. REC works the same from any screen.

   <img src="assets/steps/3-armed.png" alt="Track 1 armed" width="640">

4. Press PLAY (or REC again). The display counts four clicks, then shows REC with the time on
   tape: everything you play is recorded. STOP ends it, and the display says how long the take
   is, or exactly why nothing was recorded. STOP, then the left arrow, goes back to the start;
   PLAY plays it. To record at once with no count-in, as on the hardware, hold REC and press
   PLAY, or hold REC and play a key.

   <img src="assets/steps/4-recording.png" alt="Recording track 1" width="640">

5. Pick another sound (synth key, then 1 to 8), go back to the tape key, press T2 and record
   again while track 1 plays. Do the same on T3 and T4.

   <img src="assets/steps/5-four-tracks.png" alt="Four tracks on the tape" width="640">

6. Press the mixer key (bars). PLAY the tape and turn the four encoders to balance the tracks;
   SHIFT turns them into pans. MENU, then "Mix down the tape and export it", writes the song as
   a WAV file.

   <img src="assets/steps/6-mixer.png" alt="The mixer" width="640">

Everything is kept as you go: quit, and the next start opens the same tape, mix and screen.

## Features

| | | |
| --- | --- | --- |
| <img src="assets/features/engine.png" width="260" alt="FM engine"><br>**Fourteen engines**: four-operator FM, a plucked or bowed string, phase distortion, two spread waves through a resonant filter, up to six stacked waves, a wave shaper, a pulse pair, a coarse spectral wave, bit patterns that differ on every machine, two layers with an envelope each, noisy detuned saws, a channel vocoder, an input processor with a tuner for a microphone or an instrument, and two-oscillator drums; eight voices | <img src="assets/features/envelope.png" width="260" alt="Envelope"><br>**Envelope and play modes**: ADSR, poly, mono, legato, unison, glide, bend | <img src="assets/features/effect.png" width="260" alt="Delay effect"><br>**Effect and modulator per sound**: delay, reverb, low-pass drive, gated space, dynamic low-pass, coil reverb, feedback plate, dual filter, voice codec, sideband delay, phaser, bit reducer; value, tremolo, velocity, a follower of the input, the envelope or the main out, a randomiser, four MIDI controllers |
| <img src="assets/features/sampler.png" width="260" alt="Sampling"><br>**Samplers and drums**: a chromatic sampler, a drum sampler that puts each hit on its own key with its own pan, fade and gain, and two-tone drums with a sound made for every key; a kit browser by engine, and your own folders for kits and sounds | <img src="assets/features/sequencer.png" width="260" alt="The note loop sequencer"><br>**Sequencers and tempo**: a note loop, a step grid, an arpeggiator, a note latch, paired loops, a drawn line and bouncing notes, tap tempo, metronome, MIDI clock the tape can follow, click sync out, beats nudged by ear | <img src="assets/features/mixer.png" width="260" alt="Mixer"><br>**Mixer and master**: level, pan, mute, three-band EQ, master effect, drive |
| <img src="assets/features/help.png" width="260" alt="Help"><br>**Help on the panel**: hold the speech-bubble key to see every key's name and what each encoder does | <img src="assets/features/menu.png" width="260" alt="MENU"><br>**MENU**: every task in words, with the press that does it on the panel | <img src="assets/features/studio.png" width="260" alt="Studio look"><br>**Studio look**: the other look, and the only one in the build for sale |

The tape is four stereo tracks of six minutes at 44.1 kHz in 32-bit float. Speed changes any
time, also while recording; reading is band-limited, so a slow tape loses top end as tape does.
Keys 6 to 8 chop the tape in time and hold two memories of the mixer and the speed, which meet
halfway when both are held. All that is lifted can be dropped as one merged take or into a
sampler, everything heard can be resampled onto a track, and a sound can be kept on the tape
itself. Every edit can be undone (the steps are named: "Undo 3/7: drop on track 2"). Mixdowns are
recorded live or rendered offline and exported as WAV; the four tracks export exactly as the
tape holds them.

## Controls

| Action | Mouse or trackpad | Touch | Computer keyboard | MIDI |
| --- | --- | --- | --- | --- |
| Play notes | press the keys | the keys, many fingers at once | A W S E D F T G Y H U J K O L P ; (C to E) | any keyboard, channel in Settings |
| Turn an encoder | drag up or down, wheel, two-finger scroll | drag | C/V, B/N, M/comma, period/slash | CC 46 to 49 |
| Fine turn, second row | SHIFT held or tapped first (Shift+wheel works too) | tap SHIFT, then turn | hold Shift | |
| Volume | drag or scroll the knob by the speaker | drag the knob | [ and ] | |
| Modes, T1-T4 | click | tap | Alt (Option) with 1-4 modes, 5-8 T1-T4, 9 sequencer; also F5-F8 and F1-F4 | CC 93 picks synth or drum |
| Keys 1-8 | click; hold 2 s to save the sound | tap; hold to save | 1 to 8 | |
| Folders of sounds | SHIFT then a key 1-8, then SHIFT and T1 for a new folder, LIFT and DROP to copy, T1 to T4 to name and delete | the same; buttons under the list in a tall window | the same keys; also MENU | |
| Record, play, stop | click | tap | R, Space, and the panel keys | |
| Lift, drop, split | click | tap | Up and Down (or 9 and 0), and - | |
| Rewind, fast-forward, octave | the arrow keys, held or tapped | the same | Left and Right, or Z and X | |
| Undo, redo a tape edit | the tape key, then the arrows | the same, or hold the tape key with an arrow | Ctrl or Cmd+Z, with Shift to redo; Alt+3 held with Left or Right | |
| MENU and help | SHIFT then the speech bubble, or the square key; the speech bubble alone is help | the same | Tab, and the backtick for help | |
| Mixdowns; with SHIFT, system settings, MIDI controller, devices | the output key (circle) | the same | \\ | |
| Lessons | MENU, first row; Back, Skip step, Quit beside the top line | the same | F12; Page Up back a step, Page Down skip | |
| What is this? | help on, then press any control | the same | backtick, then any key | |

Every gesture above is driven through the window's own event path in the tests
(`crates/reel-app/tests/real_window*.rs`, `hardware_keys.rs`), and judged by what is heard,
shown or written, not by the model alone.

## Using the official guide

The hardware layout follows the official field guide of the hardware it is modelled on (the
newer model), so that guide's pages can be read as this app's manual. `PARITY.md` goes through it
procedure by procedure, with the page, the presses, and whether the app does the same, differs,
has no use for it on a computer, or the guide is unclear; every "same" row names a test that makes
those presses through the window.

What works as written:

- **Tape** (pages 39 to 42): recording with REC held and PLAY or a key, SHIFT then REC and the
  count-in, PLAY, STOP, the arrows, lift, drop, split and their SHIFT presses, loop in, loop
  out, loop and reverse on keys 1 to 5, the four encoders (scrub and slide, loop out and loop in,
  speed, record level), SHIFT then PLAY backwards, SHIFT then SYNTH or DRUM to revert, chop on
  key 6, the memories on 7 and 8, the beat grid (SHIFT then STOP), beat markers (SHIFT with the
  arrows; with the loop on they move the loop), and merge drop (SHIFT then DROP). The memories
  cover the mixer's screens, the tape speed and the record level, not a sound's own values. There
  is no record pan. Unclear in the guide: what REC alone does, and whether undo is the tape key or
  SHIFT with the arrows (the tape key here).
- **The keys and the synth** (pages 5 to 22): the mode keys, T1 to T4 in each mode, the encoders
  and their colours, keys 1 to 8 and their list with SHIFT, holding a key to save, folders
  for saved sounds in that list (SHIFT then T1 makes one, LIFT then DROP copies a sound into it;
  the guide leaves open which of T1 to T4 renames or deletes what, so here T1 names and T2 deletes
  the folder, T3 names and T4 deletes the sound), the engine chooser (SHIFT then T1, blue, T1),
  the envelope and SHIFT for the play settings, and the engines (FM, phase, string, dual wave,
  wave stack, wave shaper, pulse pair, spectral wave, bit pattern, two-layer, noisy saws, channel
  vocoder, input processor, sampler) with their encoders as named.
- **Effects and modulators** (pages 23 to 34): T3 and T4 add and switch the module, SHIFT with
  them chooses; every effect with each encoder doing what the guide names, and the value,
  tremolo, velocity, follower, randomiser and MIDI controller modulators with their taps and
  SHIFT presses. The follower has no tilt source: a computer has no such sensor.
- **Drums** (pages 35 to 38): keys 1 to 8 and the kit browser with SHIFT, the drum sampler's
  encoders, their taps (cents, and zoom on the in and out points) and its SHIFT row with the
  channels and the fade's end on taps, its hit shaper on T2 (T2 again shows the envelope a follower
  can listen to), and the drum synth with a sound per key.
- **Mixdowns** (page 55): the output key, then T4 records, T2 completes, T3 turns to the other
  side and T1 plays. A side that holds a mixdown asks before it is recorded over.
- **Mixer** (pages 43 to 46): levels, SHIFT and T1 to T4 to mute, pan, EQ, master effect and
  master out, SHIFT then MIXER for the sound path.

Help with another key works as written (help on, then a press says what that key does); SHIFT then
help opens MENU rather than a built-in guide, and the radio, USB, battery and firmware pages are
about the hardware itself.

## For users of the hardware

**The same.** Every key sits where the hardware has it on its grid: speaker, volume knob, help and
metronome, the display, four encoders (blue, ochre, gray, orange), the input and output keys, the
mode keys, T1 to T4, keys 1 to 8 with the tape's tricks above them, the sequencer key, lift, drop
and split, record, play and stop, the arrows and SHIFT, and the keyboard of fourteen white keys
from F to E. The presses are the guide's: T1 to T4 per mode; SHIFT then T1, T3 or T4 for the
engine, effect and modulator choosers; the tape's tricks on 1 to 8 (loop in, loop out, loop,
break, reverse, chop, two memories); SHIFT then TAPE for the tapes; the tape key with the arrows
to undo and redo; REC held with PLAY, or REC held while you play a key, to record at once; SHIFT
then REC to arm and PLAY to count in; STOP held with an arrow to go to the start or the end of the
last take (from the older model's guide), on any screen; SHIFT then LIFT for all tracks; SHIFT
then PLAY to play backwards; SHIFT then T1 to T4 on the mixer to mute; the output key for
mixdowns, and SHIFT with it for the system screen: settings on T1, this panel as a MIDI controller
on T2, the MIDI devices on T3; the metronome key for tempo: tap presses, blue, the sync mode on
ochre, tape speed on gray, and the arrows to nudge the beat. Click sync there puts a loud pulse on
the left of the output for other machines and all sound on the right; it starts only with a tap on
ochre, says so on every screen, and is off again after a restart.

**Tracks on outputs of their own.** With an output of eight channels or more, chosen by name in
Settings, orange on the last page of the system settings (SHIFT, the output key, T1, then blue
to system), or "Channels out" in Settings, sends more than the main out:

| Channels | 1-2 | 3-4 | 5-6 | 7-8 | 9-10 |
| --- | --- | --- | --- | --- | --- |
| 2 (the start) | main | main | main | main | main |
| 8 | track 1 | track 2 | track 3 | track 4 | silent |
| 10 | main | track 1 | track 2 | track 3 | track 4 |

Tracks go out as the tape plays them, with its speed, loop, chop, brake and style, but before the
mixer, the equaliser, the effect, the drive and the volume. With 10 the keys, the metronome and a
mixdown being played are on the main out; with 8 they go with the chosen track, or the one being
recorded, and nothing follows the volume. The display names what each pair carries. An output
with too few channels says so and plays in stereo. The setting belongs to the output it was made
on, changes nothing that is recorded or exported, and with click sync only 2 and 10 can be used.

**Added, without moving a key.** A coach line above the panel names the next useful press, and
the status line under it says what just happened. MENU lists every task in words (SHIFT then
help, the square key beside the volume knob, or Tab). Every held pair also works tapped one
after the other, so one mouse pointer does everything: SHIFT then a key, the tape key then an
arrow. Undo steps are named. Holding help shows each key's name. The computer keyboard follows
the panel's rows. The settings page switches to the studio look.

The display says in large words what the tape is doing (ARMED - TRACK 1, the count-in, REC with
the time on tape, PLAYING - NOT RECORDING), the key to press next pulses, and every tape press
is confirmed for a moment; after STOP it says how long the take is or why nothing was recorded.
Where the guide gives a press no job, it has one here: REC tapped alone arms, REC again while
armed starts recording (a setting under "Added to the hardware's presses", on), and REC while
the tape plays records from there at once. One addition changes what a key does, so it starts
off: with "Armed: a key starts recording" on, the first note played while armed and stopped
starts the recording; with "STOP then an arrow, on any screen" on, a tapped STOP followed
within three seconds by an arrow goes to the start or end on the synth, drum and mixer screens
instead of changing the octave (in TAPE it always does). Leaving the sampling screen without
sampling anything gives the sound back its engine. What REC tapped alone, and REC while the tape
plays, do on the hardware is not stated in its guide; both are marked unconfirmed in
`PARITY.md`.

**Different.** The two memories (keys 7 and 8) do not cover a sound's own values. SHIFT then help
opens MENU rather than a built-in guide. The count-in is switched in MENU (on the hardware in its
settings). The input key with SHIFT lists WAV files, except on the vocoder, the input processor
and a sound whose modulator follows the input, where it opens the input screen. `PARITY.md` lists
every behaviour with its status and the test that proves it. In a narrow window (portrait) the
same keys are drawn in the studio arrangement, and the volume knob and output key are left to
MENU.

## Install and build

You need a current stable Rust (edition 2024) and [just](https://github.com/casey/just).

- **macOS**: `just run`. The window uses the Mac's sound output; MENU, then Settings, picks
  another one.
- **Linux**: install the ALSA headers first (`sudo apt install build-essential pkg-config
  libasound2-dev` on Debian or Ubuntu), then `just run`. `just install-desktop` adds a menu entry
  and icons; [docs/target-bench.md](docs/target-bench.md) covers touchscreen laptops and the
  Raspberry Pi.
- **Windows**: not tried yet; it builds with `cargo build -p reel-app` where the Rust audio
  crates build.

```
just run            # the private build, hardware layout first
just run-release    # the build for sale: the studio look only
just check          # format check, clippy, every test, and the build for sale's tests
just media <dir>    # repaint the README's pictures and films (no window, no sound device)
just demos <dir>    # render the engines and the tape as WAVs and print measurements
just listen <dir>   # render the effects, modulators, samplers, sequencers and a mixdown as WAVs
just cost           # what the audio callback costs on this machine
```

Settings live in the platform's config folder and sounds in its data folder;
`REELSYNTH_CONFIG_DIR` and `REELSYNTH_DATA_DIR` move them. Tests never touch either: they use
temporary folders and a null audio backend, and open no window.

## Troubleshooting

**No sound.** Read the line at the top: it names the problem. If no output opened, open MENU,
then Settings, tap the output you listen through, then tap it again. Check the volume knob (and
the master out on the mixer's T4): 80 is as mixed, 0 is silent. SHIFT then the mixer key shows
the sound path from the keys to the output and names any level at zero in red.

**Tracks do not go out apart.** The system page names the output and how many channels it has.
On Linux choose the interface itself, not the system's default or a sound server's output, which
may mix the channels down to two.

**Nothing recorded.** A track records only while armed and playing: T1 to T4, then REC (the
display says ARMED), then PLAY, and the take ends at STOP. PLAY alone plays the tape without
recording, and the display says PLAYING - NOT RECORDING; REC then records from there. After STOP
the display names what went wrong: no track armed, the record level at 0, or a sound that makes
no sound (a sampler with nothing sampled). If the top line says the record level
is 0, turn the orange encoder up on the tape screen. Recording adds to what is on the track; the
coach says so before it starts. For sampling, the input is chosen once in Settings, and a take
that holds nothing says why (no input, level zero, or nothing above the threshold).

**The vocoder or the input processor is silent.** Both work on a sound input, which is off until
you choose one: press SAMPLE, turn the blue encoder to the input, press SAMPLE again. SAMPLE once
more turns it off. Nothing listens before that, and the input closes when you go to another sound.
The input is heard only while a key is held, because a microphone near loudspeakers howls; with
headphones on, the gray encoder of the input screen (SHIFT then SAMPLE) makes the input processor
heard always. If the display says the input sends nothing or only silence, allow the app (or the
terminal it was started from) to use the microphone in the system's privacy settings.

**The keys play nothing.** If the display says KEYS PLAY NO SOUND HERE, the panel is a MIDI
controller: press T2 or BACK. It is never one after a restart.

**Playing other instruments.** Choose the MIDI output on the device list (T3 of the system
screen) or in Settings. Notes and sequences then go to it on channel 1 unless another is set,
and in beat match it also gets clock, start, stop and song position. Filters there keep clock,
notes or the rest from going in, out or either way. A Bluetooth device is paired in the system
first (on macOS in Audio MIDI Setup) and then listed as any other.

**The MIDI keyboard is silent.** Choose it in MENU, then Settings. The chosen keyboard is
followed when it is unplugged and plugged in again, even at another port, and a newly chosen
keyboard is heard on every channel. A note on a channel other than the one chosen is kept out,
and the top line says which channel it came on and which is listened to.

## Documentation

- [docs/WORKFLOW.md](docs/WORKFLOW.md): every task walked as a new user, each one a test, with
  the presses checked against the hardware's guide.
- [PARITY.md](PARITY.md): each behaviour of the hardware, its status here and its proof.
- [docs/listening.md](docs/listening.md): what to listen for in the demo renders.
- [docs/target-bench.md](docs/target-bench.md): Linux touchscreen machines and the Raspberry
  Pi, and the benches that say whether it keeps up.

| Crate | Contents |
| --- | --- |
| `reel-dsp` | engines, samplers, envelope, voices, oversampling, effects, the mix bus's EQ and drive, modulator shapes, signal measurements, WAV reading and writing |
| `reel-tape` | tape, takes and edits, varispeed reading and writing, the chop, styles, the demos tool |
| `reel-core` | sound model, modulation, sequencers and the clock, the instrument the audio callback runs, the mixer and master, mixdown recording and offline renders |
| `reel-audio` | audio output and sound input by device id, a null backend for tests, command queues, device and MIDI listing, MIDI parser and MIDI output |
| `reel-app` | the panel model, window, drawing and input, offscreen renderer, settings and session files |
