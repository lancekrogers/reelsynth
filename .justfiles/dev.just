# Build, test and quality gates.

# Build every crate
build:
    cargo build --workspace

# Run all tests
test *args:
    cargo test --workspace {{args}}

# Format the code
fmt:
    cargo fmt --all

# Clippy on every target, warnings are errors
lint:
    cargo clippy --workspace --all-targets -- -D warnings

# Formatting check, lint and tests: run before every commit
check:
    cargo fmt --all --check
    just lint
    just test

# Open the instrument's window (plays through the chosen output)
run *args:
    cargo run -p reel-app --release -- {{args}}

# The offline measurements for the target machine: CPU, tape speeds, tape switching, memory
[positional-arguments]
measure *args:
    cargo run --release -q -p reel-app --bin reel-bench -- measure "$@"

# What the audio callback costs on this machine, in release mode
cost:
    cargo test --release -p reel-audio --test cost -- --ignored --nocapture
