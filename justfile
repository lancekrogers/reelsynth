#!/usr/bin/env just --justfile
# reelsynth: four-track tape synthesizer. Run `just` for the recipes.

set dotenv-load := false
set windows-shell := ["powershell.exe", "-NoLogo", "-NoProfile", "-Command"]

[doc('Benches for the target machine: engine and measure (no device), list and device (at the machine)')]
mod bench '.justfiles/bench.just'

[doc('The iPad app: simulator and device (docs/ipad.md)')]
mod ios '.justfiles/ios.just'

[doc('The Android app: checks, APK and log (docs/android.md)')]
mod android '.justfiles/android.just'

import '.justfiles/dev.just'
import '.justfiles/install.just'
import '.justfiles/desktop.just'
import '.justfiles/demos.just'
import '.justfiles/media.just'

[private]
@default:
    just --list --unsorted
