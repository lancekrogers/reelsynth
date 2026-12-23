# The iPad app (docs/ipad.md): reel-mobile inside an Xcode project made by xcodegen.

set working-directory := '..'

app := 'crates/reel-mobile/ios'
products := 'target/xcode/Build/Products'
bundle := 'org.example.reelsynth'

# Lint the iPad app for the device and the simulator, and test what `just install-ipad` chooses
check:
    python3 -B crates/reel-mobile/ios/test_install.py
    cargo clippy -p reel-mobile --target aarch64-apple-ios -- -D warnings
    cargo clippy -p reel-mobile --target aarch64-apple-ios-sim -- -D warnings

# Write the Xcode project from project.yml (needs xcodegen)
project:
    xcodegen generate --quiet --spec {{app}}/project.yml

# Build for the simulator, without signing
sim-build: project
    xcodebuild -project {{app}}/reelsynth.xcodeproj -scheme reelsynth -sdk iphonesimulator \
        -configuration Debug -derivedDataPath target/xcode -quiet CODE_SIGNING_ALLOWED=NO build

# Build, install and start in a simulator (name or udid; default: the booted one, else the first iPad); `do` is a list of presses (src/script.rs)
sim-run device="" do="": sim-build
    #!/usr/bin/env bash
    set -euo pipefail
    want={{quote(device)}}
    list="$(xcrun simctl list devices available)"
    if [[ "$want" =~ ^[0-9A-F-]{36}$ ]]; then
        udid="$want"
    elif [ -n "$want" ]; then
        udid="$(grep -F "    $want (" <<< "$list" | head -1 | grep -oE '[0-9A-F-]{36}' || true)"
    else
        udid="$(grep -F '(Booted)' <<< "$list" | grep -m1 -oE '[0-9A-F-]{36}' || true)"
        [ -n "$udid" ] || udid="$(grep -F '    iPad' <<< "$list" | head -1 | grep -oE '[0-9A-F-]{36}' || true)"
    fi
    [ -n "$udid" ] || { echo "sim-run: no simulator named '$want' (xcrun simctl list devices available)"; exit 1; }
    xcrun simctl bootstatus "$udid" -b > /dev/null
    xcrun simctl install "$udid" {{products}}/Debug-iphonesimulator/reelsynth.app
    xcrun simctl launch --terminate-running-process "$udid" {{bundle}} --do {{quote(do)}}
    echo "log: xcrun simctl spawn $udid log stream --predicate 'process == \"reelsynth\"'"
    echo "see: open -a Simulator"

# Screenshot of a simulator (default: the booted one)
sim-shot file device="booted":
    xcrun simctl io {{quote(device)}} screenshot {{quote(file)}}

# Build for a device without signing, to check that it links
device-build: project
    xcodebuild -project {{app}}/reelsynth.xcodeproj -scheme reelsynth -sdk iphoneos -configuration Release \
        -derivedDataPath target/xcode -quiet CODE_SIGNING_ALLOWED=NO build
