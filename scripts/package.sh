#!/usr/bin/env bash
# Makes this system's release download in target/dist: package.sh mac|linux
set -euo pipefail
cd "$(dirname "$0")/.."
dist="$PWD/target/dist"
work="$(mktemp -d "${TMPDIR:-/tmp}/reelsynth-package.XXXXXX")"
trap 'rm -r -- "$work"' EXIT
mkdir -p "$dist"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
target="$(cargo metadata --format-version 1 --no-deps | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')"

# One app for Apple silicon and Intel
mac() {
    export MACOSX_DEPLOYMENT_TARGET=11.0
    local arch s app="$work/reelsynth.app" icons="$work/reelsynth.iconset"
    for arch in aarch64 x86_64; do
        cargo build --release --locked -p reel-app --bin reelsynth --target "$arch-apple-darwin"
    done
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$icons"
    lipo -create -output "$app/Contents/MacOS/reelsynth" \
        "$target"/{aarch64,x86_64}-apple-darwin/release/reelsynth
    for s in 16 32 128 256 512; do cp "assets/icons/reelsynth-$s.png" "$icons/icon_${s}x${s}.png"; done
    for s in 16 32 128 256; do cp "assets/icons/reelsynth-$((s * 2)).png" "$icons/icon_${s}x${s}@2x.png"; done
    iconutil -c icns "$icons" -o "$app/Contents/Resources/reelsynth.icns"
    cp LICENSE "$app/Contents/Resources/LICENSE.txt"
    python3 scripts/licences.py "$app/Contents/Resources/THIRD-PARTY.txt"
    sed "s/VERSION/$version/" assets/Info.plist > "$app/Contents/Info.plist"
    plutil -lint -s "$app/Contents/Info.plist"
    codesign --force --sign - "$app"
    ditto -c -k --norsrc --noextattr --noacl --keepParent "$app" "$dist/reelsynth-macos.zip"
    echo "$dist/reelsynth-macos.zip"
}

linux() {
    local dir="$work/reelsynth" out
    out="$dist/reelsynth-linux-$(uname -m).tar.gz"
    cargo build --release --locked -p reel-app --bin reelsynth
    mkdir -p "$dir"
    cp "$target/release/reelsynth" "$dir/"
    strip "$dir/reelsynth"
    cp assets/icons/reelsynth-512.png "$dir/reelsynth.png"
    cp LICENSE "$dir/LICENSE.txt"
    python3 scripts/licences.py "$dir/THIRD-PARTY.txt"
    tar -C "$work" -czf "$out" reelsynth
    echo "$out"
}

case "${1:-}" in
    mac | linux) "$1" ;;
    *) echo "package.sh mac|linux" >&2; exit 2 ;;
esac
