# The Android app (docs/android.md): reel-mobile inside a Gradle project.

set working-directory := '..'
set windows-shell := ['powershell.exe', '-NoLogo', '-NoProfile', '-Command']

app := 'crates/reel-mobile/android'
python := if os() == 'windows' { 'python' } else { 'python3' }

# Lint the Android app, and test what `just install-android` chooses
check:
    {{python}} -B {{app}}/test_install.py
    {{python}} -B {{app}}/install.py --lint

# Make the APK, installing nothing
build:
    {{python}} -B {{app}}/install.py --apk

# What the app says, as it happens
log:
    adb logcat -s reelsynth AndroidRuntime
