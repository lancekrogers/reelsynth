"""What `just install-android` chooses and says, without a tablet. Run by `just android check`."""

import hashlib
import tempfile
import unittest
from pathlib import Path

from install import (
    Stop,
    after_install,
    check_java,
    check_sum,
    check_tablet,
    find_adb,
    find_ndk,
    find_sdk,
    parse_devices,
    pick_tablet,
    sdk_places,
)

LISTING = """* daemon started successfully
List of devices attached
R52X0001 device usb:1-1 product:gts9 model:SM_X710 device:gts9 transport_id:1
R52X0002 unauthorized usb:1-2 transport_id:2

"""


class Install(unittest.TestCase):
    def stops(self, words, f, *args):
        with self.assertRaises(Stop) as e:
            f(*args)
        self.assertIn(words, str(e.exception))

    def test_the_one_tablet_that_is_ready_is_used(self):
        found = parse_devices(LISTING)
        self.assertEqual(len(found), 2)
        self.assertEqual(pick_tablet(found, ""), ("R52X0001", "device", "SM X710"))

    def test_what_to_do_when_the_tablet_is_not_ready(self):
        self.stops("turn on USB debugging", pick_tablet, [], "")
        self.stops("tap Allow", pick_tablet, [("a", "unauthorized", "")], "")
        self.stops("No tablet called 'Den'", pick_tablet, parse_devices(LISTING), "Den")

    def test_two_tablets_have_to_be_told_apart(self):
        two = [("a", "device", "Tab A"), ("b", "device", "Tab B")]
        self.stops('just install-android "b"    # Tab B', pick_tablet, two, "")
        self.assertEqual(pick_tablet(two, "b")[0], "b")
        self.assertEqual(pick_tablet(two, "Tab A")[0], "a")

    def test_a_tablet_it_cannot_run_on_is_refused(self):
        self.stops("Android 10", check_tablet, 28, "arm64-v8a")
        self.stops("64-bit ARM", check_tablet, 34, "armeabi-v7a")
        check_tablet(29, "arm64-v8a,armeabi-v7a")

    def test_the_android_tools(self):
        with tempfile.TemporaryDirectory() as tmp:
            sdk = Path(tmp)
            self.stops("ANDROID_HOME", find_sdk, [sdk / "none"])
            self.assertEqual(find_sdk([sdk / "none", sdk]), sdk)
            self.stops("sdkmanager", find_ndk, sdk)
            for d in ("platform-tools", "platforms/android-36", "ndk/9.1.2", "ndk/29.0.1"):
                (sdk / d).mkdir(parents=True)
            self.assertEqual(find_ndk(sdk).name, "29.0.1")
        self.assertEqual(sdk_places({"ANDROID_HOME": "/x"}, Path("/h")), [Path("/x")])

    def test_adb_is_enough_for_the_release(self):
        with tempfile.TemporaryDirectory() as tmp:
            sdk = Path(tmp)
            self.stops("android-platform-tools", find_adb, {"PATH": ""}, [sdk])
            (sdk / "platform-tools").mkdir()
            for name in ("adb", "adb.exe"):
                (sdk / "platform-tools" / name).touch()
            self.assertEqual(find_adb({"PATH": ""}, [sdk / "none", sdk]).stem, "adb")

    def test_only_the_released_file_is_installed(self):
        good = hashlib.sha256(b"app").hexdigest()
        check_sum(b"app", f"{good}  reel.apk\n", "reel.apk")
        self.stops("not the file", check_sum, b"changed", f"{good}  reel.apk\n", "reel.apk")
        self.stops("not the file", check_sum, b"app", f"{good}  other.apk\n", "reel.apk")

    def test_java(self):
        check_java('openjdk version "21.0.1" 2023-10-17')
        self.stops("Java 17", check_java, 'java version "1.8.0_392"')
        self.stops("Java 17", check_java, "")

    def test_a_refused_install_says_why(self):
        after_install(0, "Performing Streamed Install\nSuccess")
        self.stops("came from somewhere else", after_install, 1, "[INSTALL_FAILED_UPDATE_INCOMPATIBLE: x]")
        self.stops("Install via USB", after_install, 1, "INSTALL_FAILED_USER_RESTRICTED")
        self.stops("boom", after_install, 1, "boom")


if __name__ == "__main__":
    unittest.main()
