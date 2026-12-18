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

# Clippy on every target, warnings are errors; the build for sale too
lint:
    cargo clippy --workspace --all-targets -- -D warnings
    cargo clippy -p reel-app --all-targets --features release -- -D warnings

# The app's tests in the build for sale: the studio look only
test-release *args:
    cargo test -p reel-app --features release {{args}}

# How many PARITY.md rows and guide procedures have each status
parity:
    @cargo test -q -p reel-app --test parity parity_counts -- --nocapture 2>/dev/null | grep -E '^(rows|guide)'

# Formatting check, lint and tests: run before every commit
check:
    cargo fmt --all --check
    just lint
    just test
    just test-release

# Open the instrument's window (plays through the chosen output)
run *args:
    cargo run -p reel-app --release -- {{args}}

# Open the build for sale: the studio look only
run-release *args:
    cargo run -p reel-app --release --features release -- {{args}}

# The offline measurements for the target machine: CPU, tape speeds, tape switching, memory
[positional-arguments]
measure *args:
    cargo run --release -q -p reel-app --bin reel-bench -- measure "$@"

# What the audio callback costs on this machine, in release mode
cost:
    cargo test --release -p reel-audio --test cost -- --ignored --nocapture
