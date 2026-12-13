# Offline renders. Nothing here opens an audio device.

# Write the demo WAVs to `dir` and print aliasing, CPU and tape measurements
demos dir:
    cargo run --release -q -p reel-tape --bin reel-demos -- "{{dir}}"
