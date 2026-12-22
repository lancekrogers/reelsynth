# Install the app for this user, on each system's own terms; nothing needs an administrator.
# REELSYNTH_INSTALL_DIR moves the app elsewhere (and, on Windows, the shortcut with it).

# Build the app and install it: the Applications folder, the app menu, or the Start menu
[macos]
install:
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build --release -p reel-app --bin reelsynth
    target="$(cargo metadata --format-version 1 --no-deps | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')"
    version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
    dir="${REELSYNTH_INSTALL_DIR:-$HOME/Applications}"
    work="$(mktemp -d "${TMPDIR:-/tmp}/reelsynth-install.XXXXXX")"
    trap 'rm -r "$work"' EXIT
    app="$work/reelsynth.app"
    icons="$work/reelsynth.iconset"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$icons" "$dir"
    cp "$target/release/reelsynth" "$app/Contents/MacOS/reelsynth"
    for s in 16 32 128 256 512; do cp "assets/icons/reelsynth-$s.png" "$icons/icon_${s}x${s}.png"; done
    for s in 16 32 128 256; do cp "assets/icons/reelsynth-$((s * 2)).png" "$icons/icon_${s}x${s}@2x.png"; done
    iconutil -c icns "$icons" -o "$app/Contents/Resources/reelsynth.icns"
    sed "s/VERSION/$version/" assets/Info.plist > "$app/Contents/Info.plist"
    codesign --force --sign - "$app" 2>/dev/null
    old="$dir/reelsynth.app"
    if [ -e "$old" ]; then mv "$old" "$work/old.app"; fi
    mv "$app" "$old"
    echo "installed $old"

[linux]
install:
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build --release -p reel-app --bin reelsynth
    target="$(cargo metadata --format-version 1 --no-deps | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')"
    dir="${REELSYNTH_INSTALL_DIR:-$HOME/.local/bin}"
    mkdir -p "$dir"
    install -m 755 "$target/release/reelsynth" "$dir/reelsynth"
    REELSYNTH_DESKTOP_BIN="$dir/reelsynth" just install-desktop
    echo "installed $dir/reelsynth"

[windows]
install:
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/install.ps1

# Remove what `just install` put there; your tapes, sounds and settings stay
[macos]
uninstall:
    #!/usr/bin/env bash
    set -euo pipefail
    app="${REELSYNTH_INSTALL_DIR:-$HOME/Applications}/reelsynth.app"
    if [ -e "$app/Contents/MacOS/reelsynth" ]; then rm -r "$app"; echo "removed $app"; else echo "not installed at $app"; fi

[linux]
uninstall:
    #!/usr/bin/env bash
    set -euo pipefail
    just uninstall-desktop
    bin="${REELSYNTH_INSTALL_DIR:-$HOME/.local/bin}/reelsynth"
    rm -f "$bin"
    echo "removed $bin"

[windows]
uninstall:
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/install.ps1 -Remove

# Make this computer's release download in target/dist (docs/releasing.md)
[macos]
package:
    scripts/package.sh mac

[linux]
package:
    scripts/package.sh linux

# Build the app on this Mac and install it on your iPad (docs/ipad.md): [NAME] [--dry-run]
[macos]
[positional-arguments]
install-ipad *args:
    python3 -B crates/reel-mobile/ios/install.py "$@"

# Install the app on a connected Android tablet (docs/android.md): [SERIAL] [--build] [--dry-run]
[unix]
[positional-arguments]
install-android *args:
    python3 -B crates/reel-mobile/android/install.py "$@"

[windows]
install-android *args:
    python -B crates/reel-mobile/android/install.py {{args}}

# Once ever: make the key Android updates are signed with, and give it to GitHub's builds
[unix]
android-key:
    #!/usr/bin/env bash
    set -euo pipefail
    umask 077
    dir="$HOME/.reelsynth-release"
    [ ! -e "$dir/android.p12" ] || { echo "$dir/android.p12 is already there; a new key could not update installed apps."; exit 1; }
    mkdir -p "$dir"
    openssl rand -hex 24 > "$dir/android.password"
    keytool -genkeypair -keystore "$dir/android.p12" -storetype PKCS12 -alias reelsynth -dname CN=reelsynth \
        -keyalg RSA -keysize 4096 -validity 18250 -storepass:file "$dir/android.password"
    openssl base64 -A -in "$dir/android.p12" | gh secret set ANDROID_KEYSTORE
    tr -d '\n' < "$dir/android.password" | gh secret set ANDROID_KEYSTORE_PASSWORD
    echo "Back up $dir: without it, nobody can update the Android app without deleting it first."
