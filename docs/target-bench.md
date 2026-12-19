# reelsynth on the target machine: install, benches and what to report

This page covers a Linux touchscreen laptop (a GPD-class pocket PC) and a Raspberry Pi 5 or 4.
It explains how to install reelsynth, how to measure whether the machine plays it without
dropouts, and what to send back. It ends with a results table to fill in.

| Bench | Opens a device | Makes sound | What it answers |
| --- | --- | --- | --- |
| `just bench engine` | no | no | Is the CPU fast enough? Times the real audio callback under a dense session. |
| `just measure` | no | no | CPU per engine, the tape at each speed, how long switching tapes takes, memory. |
| `just bench list` | queries outputs | no | Which outputs there are, and their ids. |
| `just bench device` | output | no (silence) | Does the audio stack call back on time at a given buffer, with no errors? |

`list` and `device` refuse to start unless `--i-am-at-the-machine` is given, so a script or a
remote session can never open an audio device by accident.

## The load

The benches all use one session, built in memory. Only `measure` touches files: it writes its
own tapes in a new folder under the system temp folder, reads them back, and removes them however
it ends.

- Eight held FM notes, each with Reverb and Tremolo. A new note replaces one every 47 callbacks
  (0.25 s at 256 frames, 63 ms at 64), and every 30 ms in the device bench, as fingers would.
- A four-track tape, one tone per track, playing at twice its speed. This reads the tape
  band-limited, the costliest way it is read.
- The mixer with the EQ on, the master Reverb on and the drive at half. In the device bench the
  master out is turned fully down, so the session runs at full cost but plays silence.

## 1. Prepare the machine

Packages, from a terminal (Debian, Ubuntu and Raspberry Pi OS names). The build needs the
ALSA headers and `pkg-config`; the window libraries are loaded at run time and ship with any
desktop.

```sh
sudo apt update
sudo apt install -y build-essential pkg-config libasound2-dev git just
```

Rust, through rustup (the workspace needs a current stable Rust, edition 2024):

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
. "$HOME/.cargo/env"
rustup default stable && rustup update stable
```

Then clone the repository and run `just check` once. It builds everything and runs the tests,
which open no device and no window.

- **Raspberry Pi**:
  - A Pi 5 needs its active cooler for sustained load. Otherwise it throttles, and the numbers
    measure the heat.
  - `vcgencmd get_throttled` should print `0x0` after each long run. Any other value means that
    run does not count.
  - Pi 5 has no analog jack, so use a USB audio interface (or HDMI, for comparison only).
  - Pi 4's 3.5 mm output works for the device bench.
- **Pocket PC**: plug it in. Set the power profile to performance for the benches, and note
  the profile in the results.

### Real-time priority for the audio callback

On Linux, the first audio callback asks for real-time scheduling (`SCHED_FIFO`, priority 60).
reelsynth calls the system directly for this; it adds no extra library. The system grants it
only when your user may raise priorities. Settings shows which happened, on the "Timing" row
under Sound output: `priority real-time`, or `normal (real-time not permitted: needs an rtprio
limit)`.

To allow it (once, needs sudo):

```sh
ulimit -r                         # 0 means not allowed for this shell
sudo usermod -aG audio "$USER"    # many distributions already grant the audio group rtprio
cat /etc/security/limits.d/*audio* 2>/dev/null   # look for: @audio - rtprio 95
# if there is no such line:
echo '@audio - rtprio 95' | sudo tee /etc/security/limits.d/95-audio.conf
# then log out and in again; `ulimit -r` should now print 95
```

macOS and Windows run audio callbacks at their own audio priority, so the row says `set by the
system` there.

A PREEMPT_RT kernel is optional. Try it only if the device bench shows late callbacks or stream
errors that the engine bench cannot explain (engine p99.9 well under budget). If you do, label
those rows RT.

## 2. Engine bench and measurements (no device)

```sh
just bench engine                       # 48 kHz; 64, 128, 256 and 512-frame blocks; 10 s each
just bench engine --rate 44100 --seconds 30
just bench engine --block 128 --seconds 60
just measure                            # eight tapes of 30 s a track
just measure --seconds 360              # eight full tapes: about 4 GB under the temp folder (see below)
```

Reading the engine bench:

- Each row shows the mean, p50, p99, p99.9 and longest time inside the callback, in µs and as a
  percentage of the block's real-time budget (block / rate).
- It also counts callbacks over 50 % and over 100 % of budget.
- The first second is rendered untimed, so the session is warm before timing starts.
- The callback renders whatever block the device asks for, so small blocks pay the fixed cost of a call more often. **Judge by
  p99.9 and the longest time, not the mean.** A row with any callback over 100 % would drop out
  on a device.

On Linux the temp folder is often `/tmp` in memory (tmpfs). Before `--seconds 360`, check
`df -h /tmp` shows over 5 GB free and the machine has 8 GB of memory: the bench writes all six
minutes of each track in one go, which takes far more memory than the app recording a track
(the app streams it to disk). On a 4 GB Pi, use the default 30 s, or point `TMPDIR` at a folder
on the SD card or SSD.

`just measure` prints:

- CPU per engine, as % of one core, with one voice and with eight.
- The tape's four tracks at speeds 1 to 4, with how many tape reads missed (a miss is silence
  where audio should be; it should stay 0).
- The dense session's total.
- The time to open a tape, and to switch to it and hear it: open, hand it to the audio side,
  PLAY, first sound.
- Memory (RSS) at start, after writing the tapes, and at most while playing each tape in turn.
  Writing the eight tapes is the bench's own work, not the app's.

## 3. At the machine: outputs and the device bench

These two open real devices. Run them yourself, at the machine.

```sh
just bench list --i-am-at-the-machine
just bench device --i-am-at-the-machine --seconds 60
just bench device --i-am-at-the-machine --output '<id from list>' --buffer 128 --seconds 60
```

The device bench prints:

- the output, its host, rate, channels and sample format;
- the buffer asked for and the buffer given;
- then, after the run, the number of callbacks, how many were late (took longer than the
  audio they made lasts), stream errors (xruns on ALSA), the longest callback and the priority.

Try the buffers 64, 128, 256 and 512 on the output you will play through.

The same timing shows in the app: MENU, Settings, the "Timing" row under Sound output. It counts
since the output opened.

## 4. Install and play

```sh
just install-desktop                # a desktop entry and icons under ~/.local/share
just install-desktop --fullscreen   # the same, opening fullscreen
just uninstall-desktop              # removes exactly what install-desktop wrote
```

The entry runs this checkout's release build (`just install` copies the program instead, so the
checkout can go). The install refreshes the menu and icon caches with whichever of `update-desktop-database`, `gtk-update-icon-cache`, `kbuildsycoca6` and
`xdg-desktop-menu` the system has. `just desktop-check` exercises both recipes against a scratch
folder and touches nothing else.

`just run` takes the same flags as the app (`just run --help`). Among them:

- `--output <id>` plays through that output and keeps it chosen;
- `--buffer <frames>` asks for that buffer;
- `--list-devices` prints the outputs, sound inputs and MIDI ports with their ids.

### Direct touch

A touchscreen seen only through the window gives at most two fingers on some compositors, and the
compositor may cancel held touches when a third finger lands. On Linux, reelsynth also reads the
touchscreen itself, so chords hold.

- It needs read access to the device: `sudo usermod -aG input "$USER"`, then log out and in.
- `--touch auto` (the default) reads the touchscreen when it can and quietly uses the window
  otherwise; `--touch direct` says why it cannot; `--touch window` never reads it.
- The first time, the top line asks for four taps spread over the panel. That calibrates where
  the screen's touches land in the window. The fit is kept for that window size and place, and
  is dropped if taps keep missing.
- `--touch-log <file>` writes one line per finger down and up, for reporting a miss.
- `just test touchscreen -- --ignored --nocapture` reads the real touchscreen for a moment and
  prints what it saw. Run it only at the machine.

## Results to send back

Machine, OS and kernel (`uname -a`), power profile or cooler, and output device.

| Run | Rate | Block | mean % | p99.9 % | max % | >100 % | late | stream errors | priority |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| engine | 48000 | 64 | | | | | n/a | n/a | n/a |
| engine | 48000 | 128 | | | | | n/a | n/a | n/a |
| engine | 48000 | 256 | | | | | n/a | n/a | n/a |
| device | | 128 | n/a | n/a | | n/a | | | |
| device | | 256 | n/a | n/a | | n/a | | | |

From `just measure`:

- CPU per engine;
- the tape at each speed;
- the dense session;
- tape switch time;
- memory.

From playing:

- Three fingers on three keys: do all three sound and keep sounding? (the right end of the top line shows
  whether direct touch is on.)
- How the keys and encoders feel under touch.
- Whether the tape switch is heard as a gap.

### Reference: the development Mac

Apple M4 Max, macOS, release build, 48 kHz, no device.

- Engine bench, longest callback as % of budget:
  - 64 frames: 6.6 %;
  - 128 frames: 6.6 %;
  - 256 frames: 6.1 % (mean 5.2 %);
  - 512 frames: 6.1 %;
  - none over 50 %.
- `just measure`, % of one core:
  - FM: 1.9 % (1 voice), 3.0 % (8 voices);
  - String: 0.2 % / 0.4 %;
  - Phase: 2.1 % / 3.8 %;
  - four tracks at speed 1, 2, 3 and 4: 3.0, 3.1, 2.3 and 1.8 %, with no missed reads;
  - the dense session: 5.0 %.
- Tapes, eight full ones (`--seconds 360`): opening a tape takes 0.1 ms, and switching to a tape
  and hearing it takes 6.1 ms on average (7.0 ms at most), with no missed reads.
- Memory: 9 MB at start. Playing each full tape in turn added 5 MB: a tape's audio stays on disk
  and streams. The figure after writing the tapes (6 GB for eight full tapes, 517 MB for
  30-second ones) is the bench writing six minutes per track in one go, offline. The allocator
  keeps that memory for the process; the app records through its streaming writer instead.
