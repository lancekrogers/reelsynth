#!/usr/bin/env python3
"""Builds reelsynth signed with your own Apple account and installs it on your iPad.

`just install-ipad` runs this (docs/ipad.md). It finds the iPad, the Apple team in Xcode and
the app id by itself; REELSYNTH_IOS_TEAM and REELSYNTH_IOS_BUNDLE override the last two.
"""

import argparse
import json
import os
import plistlib
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
IOS = "crates/reel-mobile/ios"
APP = "target/xcode/Build/Products/Release-iphoneos/reelsynth.app"
TARGET = "aarch64-apple-ios"
MIN_IPADOS = 17

TRUST = """
reelsynth is installed. The first time, the iPad wants you to trust yourself as its developer
(it needs to be online for this):

  1. Settings > General > VPN & Device Management
  2. tap your Apple account under Developer App, then Trust
  3. open reelsynth from the Home Screen
"""


class Stop(Exception):
    """Something the person has to do first."""


def run(*cmd, **kw):
    return subprocess.run(cmd, cwd=ROOT, text=True, **kw)


def devicectl(*args):
    """A devicectl query's result, or {}."""
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp) / "out.json"
        run("xcrun", "devicectl", *args, "--json-output", str(out), capture_output=True)
        try:
            return json.loads(out.read_text()).get("result", {})
        except (OSError, ValueError):
            return {}


def pick_ipad(devices, want):
    ipads = [
        d
        for d in devices
        if d["hardwareProperties"].get("deviceType") == "iPad"
        and d["hardwareProperties"].get("reality") != "virtual"
    ]
    if want:
        ids = lambda d: (
            d["deviceProperties"].get("name"),
            d["identifier"],
            d["hardwareProperties"].get("udid"),
        )
        ipads = [d for d in ipads if want in ids(d)]
        if not ipads:
            raise Stop(f"No iPad called '{want}' (xcrun devicectl list devices shows them).")
    near = [
        d for d in ipads if d["connectionProperties"].get("tunnelState") != "unavailable"
    ]
    if not near:
        raise Stop(
            "No iPad found. Connect it with a cable, unlock it and tap Trust when it asks\n"
            "about this computer, then run this again."
        )
    if len(near) > 1:
        names = "\n".join(
            f'  just install-ipad "{d["deviceProperties"].get("name")}"' for d in near
        )
        raise Stop(f"More than one iPad is here. Say which:\n{names}")
    ipad = near[0]
    props = ipad["deviceProperties"]
    if ipad["connectionProperties"].get("pairingState") != "paired":
        raise Stop("Unlock the iPad and tap Trust when it asks about this computer.")
    version = str(props.get("osVersionNumber") or "")
    if version and int(version.split(".")[0]) < MIN_IPADOS:
        raise Stop(f"reelsynth needs iPadOS {MIN_IPADOS} or newer; this iPad has {version}.")
    if props.get("developerModeStatus") == "disabled":
        raise Stop(
            "Turn on Developer Mode on the iPad: Settings > Privacy & Security > Developer\n"
            "Mode. It restarts; then run this again."
        )
    return ipad


def xcode_teams(prefs):
    """The teams of the accounts signed in to Xcode, by id."""
    teams = {}
    for listed in (prefs.get("IDEProvisioningTeamByIdentifier") or {}).values():
        for t in listed:
            teams[t["teamID"]] = t
    return teams


def pick_team(teams, want):
    if want:
        return teams.get(want, {"teamID": want})
    if not teams:
        raise Stop(
            "Xcode has no Apple account. Open Xcode > Settings > Accounts and add yours\n"
            "(a free one will do), then run this again."
        )
    if len(teams) > 1:
        lines = "\n".join(
            f"  REELSYNTH_IOS_TEAM={i} just install-ipad    # {t.get('teamName', '')}"
            for i, t in teams.items()
        )
        raise Stop(f"Xcode has more than one team. Say which:\n{lines}")
    return next(iter(teams.values()))


def pick_bundle(apps, team_id, want):
    """The id of the copy already on the iPad, so that its tapes stay; else one of the
    person's own, as Apple lets one team only use an id."""
    if want:
        return want
    for app in apps:
        if app.get("name") == "reelsynth":
            return app["bundleIdentifier"]
    return f"org.reelsynth.{team_id.lower()}"


def check_tools():
    if sys.platform != "darwin":
        raise Stop("An iPad app can only be built on a Mac.")
    if run("xcodebuild", "-version", capture_output=True).returncode:
        raise Stop(
            "Xcode is missing or not set up. Install it from the App Store, open it once,\n"
            "then: sudo xcode-select -s /Applications/Xcode.app"
        )
    if not shutil.which("xcodegen"):
        raise Stop("xcodegen is missing: brew install xcodegen")
    if not shutil.which("rustup"):
        raise Stop("rustup is missing: https://rustup.rs")


def add_target():
    have = run("rustup", "target", "list", "--installed", capture_output=True).stdout
    if TARGET not in have.split():
        print("Adding Rust's iPad target", flush=True)
        run("rustup", "target", "add", TARGET, check=True)


def build(ipad, team_id, bundle):
    run("xcodegen", "generate", "--quiet", "--spec", f"{IOS}/project.yml", check=True)
    built = run(
        "xcodebuild", "-project", f"{IOS}/reelsynth.xcodeproj", "-scheme", "reelsynth",
        "-destination", f"platform=iOS,id={ipad['hardwareProperties']['udid']}",
        "-destination-timeout", "60",
        "-configuration", "Release", "-derivedDataPath", "target/xcode", "-quiet",
        "-allowProvisioningUpdates", "-allowProvisioningDeviceRegistration",
        f"DEVELOPMENT_TEAM={team_id}", f"PRODUCT_BUNDLE_IDENTIFIER={bundle}", "build",
    )  # fmt: skip
    if built.returncode:
        raise Stop("The build failed; Xcode's reason is above. docs/ipad.md has the usual ones.")


def launch(device, bundle):
    started = run(
        "xcrun", "devicectl", "device", "process", "launch", "--device", device,
        "--terminate-existing", bundle, capture_output=True,
    )  # fmt: skip
    return after_launch(started.returncode, started.stdout + started.stderr)


def after_launch(code, said):
    if code == 0:
        return "reelsynth is installed and open on the iPad."
    if "explicitly trusted" in said:
        return TRUST.strip("\n")
    if "Locked" in said or "unlocked" in said:
        return "reelsynth is installed. Unlock the iPad and open it from the Home Screen."
    return f"reelsynth is installed, but did not open from here:\n{said.strip()}"


def main():
    ask = argparse.ArgumentParser(prog="just install-ipad", description=__doc__)
    ask.add_argument("ipad", nargs="?", default="", help="its name, if there are several")
    ask.add_argument("--dry-run", action="store_true", help="only say what would be done")
    args = ask.parse_args()

    check_tools()
    ipad = pick_ipad(devicectl("list", "devices").get("devices", []), args.ipad)
    prefs = run("defaults", "export", "com.apple.dt.Xcode", "-", capture_output=True).stdout
    teams = xcode_teams(plistlib.loads(prefs.encode())) if prefs else {}
    team = pick_team(teams, os.environ.get("REELSYNTH_IOS_TEAM"))
    device = ipad["identifier"]
    apps = devicectl("device", "info", "apps", "--device", device).get("apps", [])
    bundle = pick_bundle(apps, team["teamID"], os.environ.get("REELSYNTH_IOS_BUNDLE"))

    print(f"iPad    {ipad['deviceProperties'].get('name')}")
    print(f"Team    {team.get('teamName', team['teamID'])}")
    print(f"App id  {bundle}", flush=True)
    if args.dry_run:
        return
    add_target()
    print("\nBuilding (the first time takes a few minutes)", flush=True)
    build(ipad, team["teamID"], bundle)
    print("Installing", flush=True)
    put = run(
        "xcrun", "devicectl", "device", "install", "app", "--device", device, APP,
        capture_output=True,
    )  # fmt: skip
    if put.returncode:
        raise Stop(f"Not installed:\n{(put.stdout + put.stderr).strip()}")
    print(f"\n{launch(device, bundle)}")
    if team.get("isFreeProvisioningTeam"):
        print(
            "\nWith a free Apple account it opens for 7 days. Then run this again; your\n"
            "tapes stay."
        )


if __name__ == "__main__":
    try:
        main()
    except Stop as why:
        sys.exit(f"\n{why}")
    except subprocess.CalledProcessError as e:
        sys.exit(f"\n{e.cmd[0]} failed.")
    except KeyboardInterrupt:
        sys.exit(130)
