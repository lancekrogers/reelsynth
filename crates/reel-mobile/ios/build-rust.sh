#!/usr/bin/env bash
# Xcode runs this before linking: builds libreel_mobile.a for the SDK being built and copies it
# to where the project links it from.
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"
case "${PLATFORM_NAME:-iphoneos}" in
    iphoneos) target=aarch64-apple-ios ;;
    iphonesimulator) target=aarch64-apple-ios-sim ;;
    *) echo "build-rust.sh: unknown platform ${PLATFORM_NAME:-}"; exit 1 ;;
esac
if ! rustup target list --installed | grep -qx "$target"; then
    echo "build-rust.sh: run 'rustup target add $target' first (docs/ipad.md)"
    exit 1
fi
root="$(cd "$(dirname "$0")/../../.." && pwd)"
unset SDKROOT
# The engine is always built with optimizations: a debug build cannot keep up with the sound.
(cd "$root" && cargo build --release -p reel-mobile --lib --target "$target")
out="${BUILT_PRODUCTS_DIR:?}/rust"
mkdir -p "$out"
cp "$root/target/$target/release/libreel_mobile.a" "$out/libreel_mobile.a"
