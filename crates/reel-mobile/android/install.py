#!/usr/bin/env python3
"""Installs reelsynth on your Android tablet: the latest release, or one built here.

`just install-android` runs this (docs/android.md). It finds the Android tools and the tablet
by itself.
"""

import argparse
import hashlib
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
PROJECT = ROOT / "crates/reel-mobile/android"
OUT = ROOT / "target/android"
APK = OUT / "gradle/app/outputs/apk/release/app-release.apk"
TARGET = "aarch64-linux-android"
APP = "io.github.lancekrogers.reelsynth"
ACTIVITY = "org.example.reelsynth.MainActivity"
DOWNLOADS = "https://github.com/lancekrogers/reelsynth/releases/latest/download"
DOWNLOAD = "reelsynth-android.apk"
MIN_API = 29
PLATFORM = "platforms;android-36"
PARTS = f'"platform-tools" "{PLATFORM}" "build-tools;36.0.0" "ndk;29.0.14206865"'
WINDOWS = os.name == "nt"


class Stop(Exception):
    """Something the person has to do first."""


def run(*cmd, **kw):
    return subprocess.run([str(c) for c in cmd], cwd=kw.pop("cwd", ROOT), text=True, **kw)


def sdk_places(env, home):
    said = [env[k] for k in ("ANDROID_HOME", "ANDROID_SDK_ROOT") if env.get(k)]
    if said:
        return [Path(said[0])]
    return [
        home / "Library/Android/sdk",
        home / "Android/Sdk",
        home / "AppData/Local/Android/Sdk",
        Path("/opt/homebrew/share/android-commandlinetools"),
        Path("/usr/local/share/android-commandlinetools"),
        Path("/opt/android-sdk"),
    ]


def find_sdk(places):
    for p in places:
        if p.is_dir():
            return p
    raise Stop(
        "The Android tools are missing. Install Android Studio, or only its command line\n"
        "tools (on a Mac: brew install --cask android-commandlinetools), then run this again.\n"
        "If they are somewhere unusual, set ANDROID_HOME to that folder."
    )


def find_adb(env, places):
    """adb alone is enough to install the release."""
    name = "adb.exe" if WINDOWS else "adb"
    for p in places:
        if (p / "platform-tools" / name).is_file():
            return p / "platform-tools" / name
    found = shutil.which("adb", path=env.get("PATH"))
    if found:
        return Path(found)
    raise Stop(
        "adb, the tool that puts apps on a tablet, is missing. Get it with:\n"
        "  Mac      brew install --cask android-platform-tools\n"
        "  Windows  winget install Google.PlatformTools\n"
        "  Linux    your package manager: android-tools or adb\n"
        "or open the release page on the tablet and tap the APK (docs/android.md)."
    )


def check_sum(data, sums, name):
    listed = [line.split()[0] for line in sums.splitlines() if line.split()[1:] == [name]]
    if listed != [hashlib.sha256(data).hexdigest()]:
        raise Stop(f"{name} is not the file that was released; nothing was installed.")


def download(env, folder):
    base = env.get("REELSYNTH_DOWNLOADS") or DOWNLOADS
    print(f"Downloading {DOWNLOAD}", flush=True)
    for name in (DOWNLOAD, "SHA256SUMS"):
        if run("curl", "-fsSL", "-o", folder / name, f"{base}/{name}").returncode:
            raise Stop("The download failed. To build it here instead: just install-android --build")
    apk = folder / DOWNLOAD
    check_sum(apk.read_bytes(), (folder / "SHA256SUMS").read_text(), DOWNLOAD)
    return apk


def version(name):
    return [int(n) for n in re.findall(r"\d+", name)]


def find_ndk(sdk):
    """The newest NDK; also sees that the other parts are there."""
    ndks = sorted((d for d in (sdk / "ndk").glob("*") if d.is_dir()), key=lambda d: version(d.name))
    parts = [sdk / "platform-tools", sdk / PLATFORM.replace(";", "/")]
    if not ndks or not all(p.is_dir() for p in parts):
        tool = sdk / "cmdline-tools/latest/bin" / ("sdkmanager.bat" if WINDOWS else "sdkmanager")
        raise Stop(
            f"Some of the Android tools are missing. This gets them, and asks you to accept\n"
            f"Google's licence:\n\n  {tool} --install {PARTS}"
        )
    return ndks[-1]


def check_java(said):
    found = re.search(r'version "(\d+)', said)
    if not found or int(found[1]) < 17:
        raise Stop("Java 17 or newer is needed (on a Mac: brew install --cask temurin).")


def parse_devices(listing):
    """(serial, state, model) of each line of `adb devices -l`."""
    out = []
    for line in listing.splitlines():
        words = line.split()
        if len(words) < 2 or line.startswith(("List of", "*")):
            continue
        model = next((w[6:] for w in words if w.startswith("model:")), "")
        out.append((words[0], words[1], model.replace("_", " ")))
    return out


def pick_tablet(devices, want):
    if want:
        devices = [d for d in devices if want in (d[0], d[2])]
        if not devices:
            raise Stop(f"No tablet called '{want}' (adb devices -l shows them).")
    ready = [d for d in devices if d[1] == "device"]
    if not ready and any(d[1] == "unauthorized" for d in devices):
        raise Stop("Unlock the tablet and tap Allow when it asks about USB debugging.")
    if not ready:
        raise Stop(
            "No tablet found. On the tablet, turn on USB debugging: Settings > About, tap Build\n"
            "number seven times, then Settings > System > Developer options > USB debugging.\n"
            "Connect it with a cable, tap Allow when it asks, then run this again."
        )
    if len(ready) > 1:
        names = "\n".join(f'  just install-android "{s}"    # {m}' for s, _, m in ready)
        raise Stop(f"More than one Android device is here. Say which:\n{names}")
    return ready[0]


def check_tablet(api, abis):
    if api < MIN_API:
        raise Stop("reelsynth needs Android 10 or newer; this tablet has an older one.")
    if "arm64-v8a" not in abis:
        raise Stop("reelsynth is built for 64-bit ARM tablets; this one is not.")


def after_install(code, said):
    if code == 0 and "Failure" not in said:
        return
    if "INSTALL_FAILED_UPDATE_INCOMPATIBLE" in said:
        raise Stop(
            "The reelsynth on the tablet came from somewhere else (the release, or a build on one\n"
            "computer), and Android only updates an app from where it came from. Copy your\n"
            "exports out with the Files app, delete reelsynth on the tablet (that deletes its\n"
            "tapes), then run this again."
        )
    if "INSTALL_FAILED_USER_RESTRICTED" in said:
        raise Stop(
            "The tablet refused. Allow it when it asks; some makers also have Install via USB\n"
            "to turn on in Developer options."
        )
    raise Stop(f"Not installed:\n{said.strip()}")


def add_target():
    if not shutil.which("rustup"):
        raise Stop("rustup is missing: https://rustup.rs")
    have = run("rustup", "target", "list", "--installed", capture_output=True).stdout
    if TARGET not in have.split():
        print("Adding Rust's Android target", flush=True)
        run("rustup", "target", "add", TARGET, check=True)


def rust_env(ndk):
    host = {"darwin": "darwin-x86_64", "win32": "windows-x86_64"}.get(sys.platform, "linux-x86_64")
    tools = ndk / "toolchains/llvm/prebuilt" / host / "bin"
    clang = str(tools / f"{TARGET}{MIN_API}-clang") + (".cmd" if WINDOWS else "")
    ar = str(tools / "llvm-ar") + (".exe" if WINDOWS else "")
    return {
        "CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER": clang,
        "CC_aarch64_linux_android": clang,
        "AR_aarch64_linux_android": ar,
    }, tools / ("llvm-strip.exe" if WINDOWS else "llvm-strip")


def lint(ndk):
    env, _ = rust_env(ndk)
    # The lint named here is wrong about `thread_local!` on Android.
    run(
        "cargo", "clippy", "-p", "reel-mobile", "--target", TARGET, "--",
        "-D", "warnings", "-A", "clippy::missing_const_for_thread_local",
        env=os.environ | env, check=True,
    )  # fmt: skip


def build(sdk, ndk):
    env, strip = rust_env(ndk)
    # The engine is always built with optimizations: a debug build cannot keep up with the sound.
    built = run(
        "cargo", "rustc", "--release", "-p", "reel-mobile", "--lib", "--target", TARGET,
        "--crate-type", "cdylib", env=os.environ | env,
    )  # fmt: skip
    if built.returncode:
        raise Stop("The build failed; Rust's reason is above.")
    libs = OUT / "jniLibs/arm64-v8a"
    libs.mkdir(parents=True, exist_ok=True)
    made = ROOT / "target" / TARGET / "release/libreel_mobile.so"
    run(strip, "--strip-unneeded", "-o", libs / made.name, made, check=True)
    gradle = PROJECT / ("gradlew.bat" if WINDOWS else "gradlew")
    packed = run(
        gradle, "--quiet", "--console=plain", "assembleRelease", cwd=PROJECT,
        env=os.environ | {"ANDROID_HOME": str(sdk)},
    )  # fmt: skip
    if packed.returncode:
        raise Stop("The build failed; Gradle's reason is above.")


def main():
    ask = argparse.ArgumentParser(prog="just install-android", description=__doc__)
    ask.add_argument("tablet", nargs="?", default="", help="its serial or model, if there are several")
    ask.add_argument("--dry-run", action="store_true", help="only say what would be done")
    ask.add_argument("--build", action="store_true", help="build it here instead of downloading the release")
    ask.add_argument("--apk", action="store_true", help="build the APK and install nothing")
    ask.add_argument("--lint", action="store_true", help=argparse.SUPPRESS)
    args = ask.parse_args()

    places = sdk_places(os.environ, Path.home())
    building = args.build or args.apk or args.lint
    if building:
        sdk = find_sdk(places)
        ndk = find_ndk(sdk)
    if args.lint:
        add_target()
        lint(ndk)
        return
    if building:
        java = run("java", "-version", capture_output=True) if shutil.which("java") else None
        check_java(java.stderr if java else "")
    if not args.apk:
        adb = find_adb(os.environ, places)
        listing = run(adb, "devices", "-l", capture_output=True).stdout
        serial, _, model = pick_tablet(parse_devices(listing), args.tablet)
        on = (adb, "-s", serial)
        prop = lambda k: run(*on, "shell", "getprop", k, capture_output=True).stdout.strip()
        check_tablet(int(prop("ro.build.version.sdk") or 0), prop("ro.product.cpu.abilist"))
        print(f"Tablet   {model or serial}, Android {prop('ro.build.version.release')}", flush=True)
    if building:
        print(f"Android  {sdk}\nNDK      {ndk.name}", flush=True)
    if args.dry_run:
        return
    if building:
        add_target()
        print("\nBuilding (the first time takes a few minutes)", flush=True)
        build(sdk, ndk)
    if args.apk:
        print(f"\n{APK.relative_to(ROOT)}")
        return
    with tempfile.TemporaryDirectory() as tmp:
        apk = APK if building else download(os.environ, Path(tmp))
        print("Installing", flush=True)
        put = run(*on, "install", "-r", apk, capture_output=True)
    after_install(put.returncode, put.stdout + put.stderr)
    run(*on, "shell", "am", "start", "-n", f"{APP}/{ACTIVITY}", capture_output=True)
    print("\nreelsynth is installed and open on the tablet.")


if __name__ == "__main__":
    try:
        main()
    except Stop as why:
        sys.exit(f"\n{why}")
    except subprocess.CalledProcessError as e:
        sys.exit(f"\n{e.cmd[0]} failed.")
    except KeyboardInterrupt:
        sys.exit(130)
