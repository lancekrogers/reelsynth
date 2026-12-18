# Offline renders. Nothing here opens an audio device.

# Write the demo WAVs to `dir` and print aliasing, CPU and tape measurements
demos dir:
    cargo run --release -q -p reel-tape --bin reel-demos -- "{{dir}}"

# Render each effect, modulator, both samplers, the sequencers and a mixdown into `dir`, with what to listen for
listen dir:
    cargo run --release -q -p reel-app --bin reel-bench -- listen "{{dir}}"
