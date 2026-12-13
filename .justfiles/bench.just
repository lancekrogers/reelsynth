# Benches for the machine the instrument runs on (docs/target-bench.md). `engine` and
# `measure` open no device; `list` and `device` open real devices and need
# --i-am-at-the-machine from you.

set working-directory := '..'

export CARGO_BUILD_BUILD_DIR := justfile_directory() / ".build-private"

# Time the audio callback under a dense session, no device (options: just bench engine --help)
[positional-arguments]
engine *args:
    cargo run --release -q -p reel-app --bin reel-bench -- engine "$@"

# CPU per engine voice, tape at speeds 1 to 4, tape load and switch time, memory; no device
[positional-arguments]
measure *args:
    cargo run --release -q -p reel-app --bin reel-bench -- measure "$@"

# List the sound outputs and their ids (queries each device, plays nothing; needs the guard)
[positional-arguments]
list *args:
    cargo run --release -q -p reel-app --bin reel-bench -- list "$@"

# Play the dense session silently through an output and report its timing (needs the guard)
[positional-arguments]
device *args:
    cargo run --release -q -p reel-app --bin reel-bench -- device "$@"
