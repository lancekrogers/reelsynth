#!/usr/bin/env just --justfile
# reelsynth: four-track tape synthesizer. Run `just` for the recipes.

set dotenv-load := false

export CARGO_BUILD_BUILD_DIR := justfile_directory() / ".build-private"

import '.justfiles/dev.just'
import '.justfiles/demos.just'

[private]
@default:
    just --list --unsorted
