<div align="center">

<img src="assets/logo.svg" alt="reelsynth" width="420">

### A tape studio you can play with your fingers.

Pick a sound. Twist it. Record it to tape. Do that four times and you have a song.

<a href="https://www.youtube.com/shorts/dSemaWw82is"><img src="assets/hands.gif" alt="Two animated hands playing reelsynth on a tablet while the third track records" width="720"></a>

**[▶ Watch Moonlight Sonata built one track at a time, with sound](https://www.youtube.com/shorts/dSemaWw82is)** (1 minute)

<p>
  <a href="#try-it"><img src="https://img.shields.io/badge/platform-macOS%20%7C%20Linux%20%7C%20Windows%20%7C%20iPad%20%7C%20Android-555" alt="Platform: macOS, Linux, Windows, iPad and Android"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/Rust-DEA584?logo=rust&amp;logoColor=white" alt="Rust"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-blue" alt="License: GPL-3.0"></a>
  <a href="https://github.com/Obedience-Corp/festival"><img src="https://img.shields.io/badge/built%20with-Festival-7c3aed.svg" alt="Built with Festival"></a>
</p>

</div>

## Why it matters

**Most music software gives you everything, so you finish nothing.** Hundreds of tracks, thousands
of presets, and a loop you never turn into a song.

reelsynth gives you four tracks, four knobs and six minutes of tape. You play a part, commit to it,
and play the next one on top. The limits are what get you to the end.

People buy dedicated hardware to work this way. Now you can do it on the laptop or tablet you
already own.

## What you get

| | |
| --- | --- |
| <img src="assets/features/engine.png" alt="The FM engine" width="400"><br>**14 sound engines.** FM, strings, drums, a vocoder for your voice and more. Four knobs shape each one, and the screen shows what they do. | <img src="assets/steps/4-recording.png" alt="Recording onto the tape" width="400"><br>**Tape that acts like tape.** Slow it down and the pitch drops. Flip it backwards, loop it, chop it, cut it up. |
| <img src="assets/features/sequencer.png" alt="The note loop sequencer" width="400"><br>**7 sequencers.** Step through a grid, hold a chord and let it roll, or drop notes into a spinning shape and let them bounce. | <img src="assets/features/mixer.png" alt="The mixer" width="400"><br>**A finished song.** Mix the four tracks, add EQ, drive and an effect, then export a WAV. |

There is also a sampler, 12 effects, MIDI in and out, and undo for every tape edit.

## You don't need to know synths

Eight short lessons run inside the app. The key to press next lights up, and your own music stays
untouched while you practise. Lost? Tap help, then press anything to see what it does.

<div align="center">
<img src="assets/learn/step.png" alt="A lesson: one sentence, and the key to press is ringed in orange" width="640">
</div>

## Try it

**[Download it](https://github.com/lancekrogers/reelsynth/releases/latest)** for macOS, Windows or
Linux. The page says how to open each one; macOS and Windows warn the first time, because the app is
not signed.

Or build it yourself, with [Rust](https://rustup.rs) and [just](https://github.com/casey/just):

```
git clone https://github.com/lancekrogers/reelsynth
cd reelsynth
just install
```

Then open **reelsynth** like any other app: from Applications on a Mac, the app menu on Linux, or the
Start menu on Windows. To try it without installing, use `just run`.

**On a tablet:** [iPad](docs/ipad.md) (built and installed from a Mac) and [Android](docs/android.md).
Both are new and have only run in simulators so far, not yet on a real tablet.

On Linux, install the sound headers first: `sudo apt install build-essential pkg-config libasound2-dev`.

**Your first minute:**

1. Press A to K on your keyboard, or tap the keys on screen.
2. Drag a coloured knob and hear the sound change.
3. Choose **Start** when the app offers a lesson.

No sound? The line at the top of the app says why.

## Already play a hardware tape synth?

The default layout puts every key where a well-known one has it, so your hands already know the way.
It follows the hardware closely, not perfectly: [PARITY.md](PARITY.md) lists every behaviour, what
differs, and the test behind each match. All the sounds are our own.

## Built with Festival

AI agents built this whole app with [Festival](https://github.com/Obedience-Corp/festival), inside a
Festival camp, from the first line of code. Festival keeps the plan, hands out the next task, and
sends work back when the evidence is thin.

The first plan built the instrument. This is the second, which filled in the rest of the features:
9 phases, 93 tasks, and sign-offs at the end of every phase, replayed from its own log and sped up.

<div align="center">
<img src="assets/festival.gif" alt="The plan filling in from 0 to 100%: phases, tasks and sign-offs, with a few sent back before they pass" width="560">
</div>

## Go deeper

- [The manual](docs/MANUAL.md): every control, feature and fix
- [Walkthroughs](docs/WORKFLOW.md): whole tasks, press by press
- On a tablet: [iPad](docs/ipad.md) and [Android](docs/android.md)
- [Touchscreens and the Raspberry Pi](docs/target-bench.md)
- [How the code is laid out](docs/MANUAL.md#the-code)

## License

Copyright (C) 2026 lancekrogers. reelsynth is free software under the [GNU General Public License,
version 3](LICENSE): use it, change it and share it, and if you distribute your version, share its
source under the same license. It comes with no warranty. The music you make with it is yours.

<sub>The hands in the film are animated from a written score; the screen and the sound come from the
app. Hand model: "Snow Rig" © Blender Foundation | <a href="https://studio.blender.org">studio.blender.org</a>,
<a href="https://creativecommons.org/licenses/by/4.0/">CC-BY 4.0</a>. Music: Beethoven, our arrangement.</sub>
