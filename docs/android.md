# reelsynth on an Android tablet

The same panel and engine as the desktop app. It needs Android 10 or newer on a 64-bit ARM tablet. It
is not in the Play Store.

<img src="media/android.png" alt="The panel on an Android tablet, recording the first track" width="720">

It has run in tablet emulators (Android 10 and 16), and not yet on a real tablet. How quickly a key
sounds differs a lot between tablets; wired or built-in output is faster than Bluetooth on all of them.

## Install

Releases after 0.1.0 have an Android download. Until there is one, [build it yourself](#build-it-yourself).

**On the tablet itself:** open the
[latest release](https://github.com/lancekrogers/reelsynth/releases/latest) in its browser, download
`reelsynth-android.apk`, open it, and allow the browser to install apps when it asks.

**From a computer**, with [just](https://github.com/casey/just), Python 3 and `adb` (on a Mac,
`brew install --cask android-platform-tools`; on Windows, `winget install Google.PlatformTools`):

1. Turn on USB debugging on the tablet: Settings > About, tap Build number seven times, then
   Settings > System > Developer options > USB debugging.
2. Connect the tablet with a cable and tap Allow when it asks.
3. From a clone of this repository:

```sh
just install-android
```

Either way again updates the app and keeps your tapes. Deleting the app deletes its tapes and sounds,
so copy them out in the Files app first.

## Build it yourself

`just install-android --build` builds this checkout and installs that. It also needs
[Rust](https://rustup.rs), Java 17 or newer and the Android tools:
[Android Studio](https://developer.android.com/studio), or only its command line tools (on a Mac,
`brew install --cask android-commandlinetools`). If parts of them are missing, it prints the command
that gets them; that one asks you to accept Google's licence.

| If | Then |
| --- | --- |
| you have several Android devices | `just install-android SERIAL`; the command lists them |
| the Android tools are somewhere unusual | set `ANDROID_HOME` to their folder |
| you change between the release and your own build, or between computers you build on | Android refuses the update: copy your tapes out, delete the app, install again |
| you only want to see what it found | `just install-android --dry-run` |
| you want the APK | `just android build` |

## What is different from a computer

- **Sound** plays through the speaker, headphones or a USB interface. While the tape runs or something
  is recorded it goes on with the app in the background or the screen off; otherwise the sound output
  stops there. When headphones come or go, the sound moves over.
- **Sampling** uses the tablet's microphone, a headset or a USB interface; choose in Settings. The
  first SAMPLE asks for permission; once you allow it, hold a key to record.
- **Files** are in the Files app under reelsynth: tapes, sounds and `exports/`.
- **WAV files** come in through the file list: SHIFT then SAMPLE, then Get a WAV file from another
  app. The file is copied into `imports/`.
- **An export** can go straight to another app: Send it to another app, once it is made.
- **MIDI**: the first keyboard plugged in plays the keys, until you choose one in Settings.
- **Saving** also happens each time the app leaves the screen. Nothing goes to Google's cloud backup.
- The system bars are hidden: swipe from an edge to see them. Back leaves the app open behind.

## Working on it

`just android check` lints for Android and tests the installer, `just android build` makes the APK,
and `just android log` shows what the app says. `install.py` builds the Rust library, then Gradle
packs it with the few Java classes in `android/app`: the activity, the service that keeps it playing
in the background, and its place in the Files app. `src/android/` is the Rust side.

In an emulator, with the emulator and a system image from `sdkmanager`:

```sh
avdmanager create avd -n tablet -d pixel_tablet -k "system-images;android-36;google_apis;arm64-v8a"
emulator -avd tablet
just install-android --build
```

[Back to the README](../README.md)
