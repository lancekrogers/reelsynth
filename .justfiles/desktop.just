# Desktop entry and icons for Linux, under the XDG data folder (~/.local/share by default).

# Build a release, then write reelsynth.desktop and the icons; the entry runs this checkout's
# binary with any flags given here (for example --fullscreen). Menu and icon caches are
# refreshed with whichever of the system's tools are present.
install-desktop *args:
    #!/usr/bin/env bash
    set -euo pipefail
    data="${XDG_DATA_HOME:-$HOME/.local/share}"
    [ -n "$data" ] || { echo "no XDG data folder"; exit 1; }
    bin="${REELSYNTH_DESKTOP_BIN:-}"  # `just install` gives the copy it made
    if [ -z "$bin" ] && [ "${REELSYNTH_DESKTOP_SKIP_BUILD:-}" != 1 ]; then cargo build --release -p reel-app --bin reelsynth; fi
    target="$(cargo metadata --format-version 1 --no-deps | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')"
    [ -n "$target" ] || { echo "cargo did not say where it builds"; exit 1; }
    bin="${bin:-$target/release/reelsynth}"
    [ "${REELSYNTH_DESKTOP_SKIP_BUILD:-}" = 1 ] || [ -x "$bin" ] || { echo "no binary at $bin"; exit 1; }
    for s in 16 32 48 64 128 256 512; do
        d="$data/icons/hicolor/${s}x${s}/apps"
        mkdir -p "$d"
        cp "assets/icons/reelsynth-$s.png" "$d/reelsynth.png"
    done
    mkdir -p "$data/icons/hicolor/scalable/apps" "$data/applications"
    cp assets/icon.svg "$data/icons/hicolor/scalable/apps/reelsynth.svg"
    exec_line="$bin"
    for a in {{args}}; do exec_line="$exec_line $a"; done
    printf '%s\n' \
        '[Desktop Entry]' \
        'Type=Application' \
        'Name=reelsynth' \
        'Comment=Four-track tape synthesizer' \
        "Exec=$exec_line" \
        'Icon=reelsynth' \
        'StartupWMClass=reelsynth' \
        'Terminal=false' \
        'Categories=AudioVideo;Audio;Music;' \
        > "$data/applications/reelsynth.desktop"
    just _refresh-desktop "$data"
    echo "wrote $data/applications/reelsynth.desktop and icons under $data/icons/hicolor"

# Remove what install-desktop wrote, and nothing else
uninstall-desktop:
    #!/usr/bin/env bash
    set -euo pipefail
    data="${XDG_DATA_HOME:-$HOME/.local/share}"
    [ -n "$data" ] || { echo "no XDG data folder"; exit 1; }
    rm -f "$data/applications/reelsynth.desktop" "$data/icons/hicolor/scalable/apps/reelsynth.svg"
    for s in 16 32 48 64 128 256 512; do
        rm -f "$data/icons/hicolor/${s}x${s}/apps/reelsynth.png"
    done
    just _refresh-desktop "$data"
    echo "removed reelsynth.desktop and its icons from $data"

# Check both recipes against a scratch data folder (never the real one); no build, no window
desktop-check:
    #!/usr/bin/env bash
    set -euo pipefail
    scratch="$(mktemp -d "${TMPDIR:-/tmp}/reelsynth-desktop-check.XXXXXX")"
    export XDG_DATA_HOME="$scratch" REELSYNTH_DESKTOP_SKIP_BUILD=1 REELSYNTH_DESKTOP_NO_SYCOCA=1
    just install-desktop --fullscreen > /dev/null
    target="$(cargo metadata --format-version 1 --no-deps | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')"
    grep -qxF "Exec=$target/release/reelsynth --fullscreen" "$scratch/applications/reelsynth.desktop"
    grep -q '^StartupWMClass=reelsynth$' "$scratch/applications/reelsynth.desktop"
    grep -q '^Icon=reelsynth$' "$scratch/applications/reelsynth.desktop"
    test -f "$scratch/icons/hicolor/512x512/apps/reelsynth.png"
    test -f "$scratch/icons/hicolor/scalable/apps/reelsynth.svg"
    just uninstall-desktop > /dev/null
    test ! -e "$scratch/applications/reelsynth.desktop"
    test -z "$(find "$scratch" -type f ! -name mimeinfo.cache ! -name icon-theme.cache)"
    find "$scratch" -depth -type d -empty -delete
    test ! -e "$scratch" || { echo "left files in $scratch"; exit 1; }
    echo "ok    install-desktop and uninstall-desktop in a scratch folder"

# Regenerate assets/icons from the icon drawn in code
icons:
    cargo run -q -p reel-app --bin reel-bench -- icons assets/icons

[private]
_refresh-desktop data:
    #!/usr/bin/env bash
    data="{{data}}"
    if command -v update-desktop-database >/dev/null && [ -d "$data/applications" ]; then
        update-desktop-database "$data/applications" >/dev/null 2>&1 || true
    fi
    if command -v gtk-update-icon-cache >/dev/null && [ -d "$data/icons/hicolor" ]; then
        gtk-update-icon-cache -f -t "$data/icons/hicolor" >/dev/null 2>&1 || true
    fi
    if [ "${REELSYNTH_DESKTOP_NO_SYCOCA:-}" != 1 ]; then
        for t in kbuildsycoca6 kbuildsycoca5; do
            if command -v "$t" >/dev/null; then "$t" >/dev/null 2>&1 || true; break; fi
        done
    fi
    if [ "${REELSYNTH_DESKTOP_NO_SYCOCA:-}" != 1 ] && command -v xdg-desktop-menu >/dev/null; then
        xdg-desktop-menu forceupdate >/dev/null 2>&1 || true
    fi
