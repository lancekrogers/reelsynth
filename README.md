# reelsynth

A four-track tape synthesizer for desktop and touch, inspired by hardware tape-synth workflows.

You play a sound, shape it with four colour-coded encoders, and record it onto a stereo
four-track tape. The tape behaves like tape: change its speed and the pitch follows, play it
backwards, record while the speed moves, and edit by lifting, dropping, splitting and joining
takes rather than on a timeline. A mixer and master section turn the four tracks into a
stereo mixdown.

## Status

The panel plays: a window with the four modes, the screen, four encoders, SHIFT, sound keys,
help, MENU and an on-screen keyboard, at any size from a phone-shaped 400x800 to a desktop. It
plays the three engines through the chosen sound output, from the on-screen keys, the computer
keyboard or a MIDI keyboard, through each sound's effect and modulator, and records it onto the
tape. The mixer shows its screen and says which version brings it.

- **First run**: a line at the top always says the next useful press. With no working output it
  leads to MENU, then Settings, where outputs, MIDI inputs and sound inputs are listed with the
  one in use marked. Choices, sounds, screens and the octave are kept per user and come back on
  the next launch.
- **Playing**: every tap on a key sounds at full velocity (an optional setting makes the top of a
  key louder than the bottom). The A row plays white keys and the row above it black keys, from C
  to the E an octave up; Z and X shift octaves.
  Encoders turn by dragging up or down, the mouse wheel, or the key pairs C/V, B/N, M/comma and
  period/slash. SHIFT works held, or tapped and then the next control. MIDI CC 46 to 49 move the
  four encoders.
- **Recording**: TAPE, then T1-T4 pick a track, REC arms it (said in words), PLAY counts in four
  clicks and records what you play; STOP ends it. A recording that would add to takes already on
  the track says so before it starts, and one that holds nothing says why. LIFT, DROP and SPLIT
  edit the take under the head (SHIFT then LIFT lifts all four tracks; with the loop on, LIFT
  takes what is between the loop points); MENU names each undo step ("Undo 3/7: drop on track
  2"), and Ctrl or Cmd+Z undoes. Keys 1-5 set the loop, break and reverse; the violet encoder
  sets the speed. MENU, then Tapes, loads, makes, renames and erases tapes and picks the style.
  A tap on the tape picture picks that track and moves the head there.

- **Engines**: FM (four operators, four routings), String (a plucked or bowed waveguide) and
  Phase (phase distortion), each with four parameters, an ADSR envelope and eight voices. FM
  and Phase run at four times the sample rate so high notes stay clean.
- **Effects and modulators**: each sound has one effect (T3) and one modulator (T4); a tap on
  T3 or T4 on its screen turns it on or off, SHIFT then T3 or T4 chooses another. Effects: a
  stereo delay whose echoes alternate sides (time free or following the tempo: tap the blue
  encoder), a reverb, and a resonant low-pass with drive. Modulators: Value (moves one engine,
  envelope or effect value in one of four shapes), Tremolo (pitch and level, five shapes, with a
  fade-in) and Velocity (key velocity to a value and to the level). A modulator's SHIFT row sets
  its shape, its clock (free or the tempo) and whether it restarts with each note.
- **Samplers**: SAMPLE opens sampling; hold a key to record, let go to stop. The source is the
  sound input chosen in Settings (by its id; a missing one is reported, never replaced), the
  output itself, or a WAV file (SHIFT then SAMPLE lists them: one tap plays a file, a second
  loads it). A take that records nothing says why: no input chosen, a level of zero, or nothing
  above the threshold. The sampler plays a recording of up to 20 s across the keys with start,
  loop and end points (a tap on a point's encoder zooms in); the drum sampler keeps 12 s and
  puts each hit of a take on its own key, with pitch, in, out, play mode (once, loop, to the
  end), direction and level per key. LIFT then DROP copies a key's slice. Recordings are kept
  as WAV files beside the sounds.
- **Sequencers and tempo**: SEQ the first time lists the two sequencers (SHIFT then SEQ, or
  MENU, lists them later). The note loop holds up to 128 notes, entered while SHIFT is held or
  after a tap on it (OCT + adds a rest, OCT - takes the last away); any key then plays it,
  transposed from C4, with hold, swing, a trigger rhythm with rotate, and forward, reverse or
  random order. The step grid has sixteen steps of up to four notes, set by tapping the grid,
  with length, rotate and back-and-forth order. Notes land on their exact sample. TEMPO opens
  the tempo screen: the blue encoder sets BPM (SHIFT first for tenths) and each further TEMPO
  press is a tap; the tempo can follow the tape's speed (bars are then drawn on the tape) or a
  MIDI clock (nudged a clock at a time); the metronome clicks while the tape or a sequencer
  plays and is never recorded. Played and sequenced notes can also go to a MIDI output chosen
  in Settings, off by default.
- **Tape**: four stereo tracks of six minutes at 44.1 kHz, 32-bit float. Recording always adds
  to what is there. Speed can change while recording or playing; reading is band-limited, so a
  fast tape does not alias and a slow one loses top end the way tape does. Takes can be lifted,
  dropped, split and joined, and every change can be undone. Four playback styles (clean,
  fine, worn, lofi) colour the sound without changing the recording. Tapes are kept in
  folders (up to eight), saved atomically, and undo and redo are capped at 64 steps.

`PARITY.md` lists every behaviour of the instrument the app follows, with its status and the
test that proves it.

## Crates

| Crate | Contents |
| --- | --- |
| `reel-dsp` | engines, samplers, envelope, voices, oversampling, effects, modulator shapes, signal measurements, WAV reading and writing |
| `reel-tape` | tape, takes and edits, varispeed reading and writing, styles, the demos tool |
| `reel-core` | sound model, modulation, sequencers and the clock, the instrument the audio callback runs; mixer to come |
| `reel-audio` | audio output and sound input by device id, a null backend for tests, command queues, device and MIDI listing, MIDI parser and MIDI output |
| `reel-app` | the panel model, window, drawing and input, offscreen renderer, settings and session files |

## Build and test

Requires a current stable Rust (edition 2024) and [just](https://github.com/casey/just).

```
just build
just check          # format check, clippy, tests
just demos <dir>    # render the demo WAVs into <dir> and print measurements
just cost           # what the audio callback costs on this machine
just run            # open the window
```

Settings live in the platform's config folder and sounds in its data folder;
`REELSYNTH_CONFIG_DIR` and `REELSYNTH_DATA_DIR` move them. Tests never touch either: they use
temporary folders and a null audio backend. Setting `REELSYNTH_PNG_DIR` makes the screen tests
and new-user walks write their pictures there.

Cargo builds into `.build-private/` in the checkout.
