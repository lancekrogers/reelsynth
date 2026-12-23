# reelsynth on an iPad

The same panel and engine as the desktop app, built as an iPad app. It needs iPadOS 17 or newer and
is not in the App Store. Apple lets an iPad install only apps signed for it, so there is no download:
you build it on a Mac and install it on your own iPad.

<img src="media/ipad.png" alt="The panel upright and sideways on a 13-inch iPad" width="720">

It has run in iPad simulators, and not yet on a real iPad: how quickly a key sounds, and how the
microphone and USB keyboards behave there, are still to be checked.

## Build and install

On a Mac with Xcode, [Rust](https://rustup.rs), [just](https://github.com/casey/just) and
[xcodegen](https://github.com/yonaskolb/XcodeGen) (`brew install just xcodegen`):

1. Add your Apple account in Xcode > Settings > Accounts. A free one will do.
2. Connect the iPad with a cable, unlock it and tap Trust.
3. Turn on Developer Mode on the iPad: Settings > Privacy & Security > Developer Mode. It shows once
   the iPad has been connected to a Mac with Xcode.
4. From a clone of this repository:

```sh
just install-ipad
```

The first time, the iPad does not open the app until you trust yourself as its developer: Settings >
General > VPN & Device Management, your account, Trust.

The same command updates the app and keeps your tapes. With a free Apple account the app opens for
seven days; run it again then. Deleting the app deletes its tapes and sounds, so copy them out in the
Files app first.

| If | Then |
| --- | --- |
| you have several iPads | `just install-ipad "Studio iPad"` |
| Xcode has several teams | `REELSYNTH_IOS_TEAM=ABCDE12345 just install-ipad`; the command lists them |
| you want an app id of your own | `REELSYNTH_IOS_BUNDLE=com.yourname.reelsynth just install-ipad`. Without it, the copy on the iPad keeps its id and a new one gets an id made from your team's. Another id is another app, with its own tapes |
| the installed copy was signed by another account | set `REELSYNTH_IOS_BUNDLE` to a new id, or delete that copy after copying its tapes out |
| you only want to see what it found | `just install-ipad --dry-run` |

Neither the team nor the app id is written into the repository.

In a simulator, with no account:

```sh
just ios sim-run                      # or: just ios sim-run "iPad mini (A17 Pro)"
just ios sim-shot shot.png
```

## What is different from a computer

- **Sound** plays through the speaker, headphones, Bluetooth or a USB interface, also with the iPad
  silenced. While the tape runs or something is recorded it goes on with the app in the background or
  the screen locked; otherwise the sound output stops there.
- **Sampling** uses the microphone or the interface that is plugged in. The first SAMPLE asks for
  permission; once you allow it, hold a key to record.
- **Files** are in the Files app under On My iPad > reelsynth: tapes, sounds and `exports/`.
- **WAV files** come in through the file list: SHIFT then SAMPLE, then Get a WAV file from another
  app. The file is copied into `imports/`.
- **An export** can go straight to another app: Send it to another app, once it is made.
- **MIDI**: the first keyboard plugged in plays the keys, until you choose one in Settings.
- **Saving** also happens each time the app leaves the screen, as iPadOS may end it there.
- Upright, the keys are drawn in the studio arrangement; sideways, in the hardware's.

## Working on it

`just ios check` lints for the device and the simulator, `just ios sim-build` and
`just ios device-build` build without signing, and `just test` covers what a tablet does differently
on the computer. A simulator cannot be tapped from a script, so there the app takes a list of presses
(`crates/reel-mobile/src/script.rs`):

```sh
just ios sim-run "" "TAPE,REC,PLAY,wait:1,key:4,wait:1,up,STOP,say"
```

`ios/main.m` calls `reel_start` in `src/ios.rs`, which opens `reel_app::tablet`. The Xcode project is
written from `ios/project.yml`; do not edit it. iOS draws with Metal through wgpu, as eframe's OpenGL
has no iOS side.

[Back to the README](../README.md)
