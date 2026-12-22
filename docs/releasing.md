# Making a release

GitHub builds every download (`.github/workflows/release.yml`) when a version tag is pushed, and
puts them in a draft release. Nobody sees it until you publish it.

1. Set `version` in `Cargo.toml`, run `just check`, and merge that. The tag has to match it.
2. From an up to date `main`:

   ```sh
   git tag v0.1.0
   git push origin v0.1.0
   ```
3. When the workflow is done, read the draft on the Releases page, say what is new above the
   table, and publish it as the latest release.

Android only updates an app signed with the same key as the installed one, so before the first tag
with an Android app, run `just android-key` once. It makes the key in `~/.reelsynth-release`, stores
it in this repository's Actions secrets, and refuses to make a second one. Back that folder up. A
tag without the key stops with this instruction.

There is no iPad download: Apple lets an iPad install only apps signed for it, so each person builds
it with `just install-ipad` ([ipad.md](ipad.md)).

Pull requests that touch the packaging build the same files and start the desktop ones, and
release nothing. `just package` makes this computer's own download in `target/dist` (macOS and Linux).

The Mac app has no Apple Developer ID and the Windows one no certificate, so both systems warn
about a copy downloaded in a browser. `just install` builds the app here, which avoids that.

[Back to the README](../README.md)
