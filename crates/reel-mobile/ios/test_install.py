"""What `just install-ipad` chooses and says, without an iPad. Run by `just ios check`."""

import pathlib
import re
import unittest

from install import Stop, after_launch, pick_bundle, pick_ipad, pick_team, xcode_teams


def ipad(name="Studio", kind="iPad", tunnel="disconnected", dev="enabled", ios="18.1", pair="paired"):
    return {
        "identifier": f"id-{name}",
        "hardwareProperties": {"deviceType": kind, "reality": "physical", "udid": f"u-{name}"},
        "deviceProperties": {"name": name, "developerModeStatus": dev, "osVersionNumber": ios},
        "connectionProperties": {"pairingState": pair, "tunnelState": tunnel},
    }


class Install(unittest.TestCase):
    def stops(self, words, f, *args):
        with self.assertRaises(Stop) as e:
            f(*args)
        self.assertIn(words, str(e.exception))

    def test_the_one_ipad_here_is_used(self):
        away = ipad("Away", tunnel="unavailable")
        found = pick_ipad([ipad("Phone", kind="iPhone"), away, ipad()], "")
        self.assertEqual(found["identifier"], "id-Studio")

    def test_what_to_do_when_the_ipad_is_not_ready(self):
        self.stops("No iPad found", pick_ipad, [], "")
        self.stops("No iPad found", pick_ipad, [ipad(tunnel="unavailable")], "")
        self.stops("Developer Mode", pick_ipad, [ipad(dev="disabled")], "")
        self.stops("tap Trust", pick_ipad, [ipad(pair="unpaired")], "")
        self.stops("iPadOS 17", pick_ipad, [ipad(ios="16.7")], "")
        self.stops("No iPad called 'Den'", pick_ipad, [ipad()], "Den")

    def test_two_ipads_have_to_be_told_apart(self):
        two = [ipad("A"), ipad("B")]
        self.stops('just install-ipad "B"', pick_ipad, two, "")
        self.assertEqual(pick_ipad(two, "B")["identifier"], "id-B")

    def test_the_team_comes_from_xcode(self):
        one = {"teamID": "AAAAAAAAAA", "teamName": "Me"}
        two = {"teamID": "BBBBBBBBBB", "teamName": "Work"}
        prefs = {"IDEProvisioningTeamByIdentifier": {"x": [one], "y": [two, one]}}
        teams = xcode_teams(prefs)
        self.stops("REELSYNTH_IOS_TEAM=BBBBBBBBBB", pick_team, teams, None)
        self.assertEqual(pick_team(teams, "BBBBBBBBBB"), two)
        self.assertEqual(pick_team(xcode_teams({"IDEProvisioningTeamByIdentifier": {"x": [one]}}), None), one)
        self.stops("Accounts", pick_team, xcode_teams({}), None)

    def test_the_copy_on_the_ipad_keeps_its_id(self):
        apps = [
            {"name": "Other", "bundleIdentifier": "com.x.other"},
            {"name": "reelsynth", "bundleIdentifier": "com.x.reel"},
        ]
        self.assertEqual(pick_bundle(apps, "AAAAAAAAAA", None), "com.x.reel")
        self.assertEqual(pick_bundle([], "AAAAAAAAAA", None), "org.reelsynth.aaaaaaaaaa")
        self.assertEqual(pick_bundle(apps, "AAAAAAAAAA", "com.mine"), "com.mine")

    def test_a_first_launch_that_is_refused_says_how_to_trust(self):
        said = "its profile has not been explicitly trusted by the user"
        self.assertIn("VPN & Device Management", after_launch(1, said))
        self.assertIn("open on the iPad", after_launch(0, ""))
        self.assertIn("boom", after_launch(1, "boom"))

    def test_the_app_has_the_version_of_the_release(self):
        here = pathlib.Path(__file__).resolve().parent
        version = re.search(r'^version = "(.+)"', (here.parents[2] / "Cargo.toml").read_text(), re.M)[1]
        self.assertIn(f'CFBundleShortVersionString: "{version}"', (here / "project.yml").read_text())


if __name__ == "__main__":
    unittest.main()
