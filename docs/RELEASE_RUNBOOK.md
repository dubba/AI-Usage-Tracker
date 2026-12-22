# Release runbook: when a release goes wrong

How to withdraw a bad release, rebuild an old one, and replace a signing key. How releases are made
is in the README ("Releases and automatic updates").

Two facts shape everything here:

- **Apps never move to a lower version.** The updater offers only versions newer than the installed
  one, so withdrawing a release protects people who have not updated yet. Everyone who already
  installed it is helped only by a newer, fixed release.
- **Never reuse a version number.** Once a version was public, some devices have it and will not
  install other contents under the same number. Releases are numbered from the git tags, so leave
  the tag of a withdrawn release in place.

## Withdraw a release

Say `v0.8.3` is bad and `v0.8.2` was good.

1. **Stop the schedule** if a fix will not be on `main` before the next run (Thursday or Sunday,
   5:15 PM Eastern):
   `gh workflow disable "Publish all platform releases"`
2. **Hide the release** by turning it back into a draft:
   `gh release edit v0.8.3 --draft`
   GitHub's "latest" is then `v0.8.2` again, so desktops read that release's `latest.json`, phones
   stop seeing `v0.8.3`, and its downloads stop working. Marking it as a pre-release is not enough:
   people with beta updates on would still be offered it. Don't delete it, as its files are
   evidence.
3. **Take it out of SideStore.** SideStore reads `sidestore-source.json` on `main`, which still
   names the withdrawn IPA. Find the commit `chore: update SideStore source for v0.8.3` with
   `git log --oneline -3 -- sidestore-source.json`, then `git revert` it and push.
4. **Check** that this prints `0.8.2`:
   `curl -sL https://github.com/dubba/AI-Usage-Tracker/releases/latest/download/latest.json | jq -r .version`
5. **Fix forward.** Revert or fix the change on `main`, add a changelog entry that says what was
   wrong, and re-enable the workflow
   (`gh workflow enable "Publish all platform releases"`). Start it by hand rather than waiting for
   the schedule. Keep `skip_validate` off unless the checks themselves are what is broken.

If the bad version exposed sign-ins, also publish a security advisory (Security tab) that says which
versions, what was exposed, and that people should sign out of the app at each provider and sign in
again. Removing an account in the app does not end its session at the provider.

## Rebuild an old release

The tag gives the source, and `package-lock.json` and `Cargo.lock` give every dependency. Not pinned:

- **Rust.** Releases use the stable compiler of that day. The run's log has the version (search it for
  `rustc 1.`); install that one with `rustup toolchain install <version>`.
- **The runner images** (`windows-latest`, `macos-15`, `ubuntu-latest`), which also set the Xcode and
  Windows SDK versions. The log's "Set up job" step names the image.

A rebuild therefore behaves the same but is not identical byte for byte, and signatures differ. To
check a published file, compare its hash with the one GitHub shows for the asset, not with a rebuild.
GitHub deletes run logs after a while, so save the log of a release you may have to rebuild.

## Replace a signing key

Secrets live in the `release` Environment and the repository's Actions secrets. Never paste one into
a chat, an issue or a log. After any change, run a release only once the checks below pass.

### Desktop updater key (`TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`)

Installed desktops accept an update only if it is signed with the key whose public half they were
built with (`plugins.updater.pubkey` in `src-tauri/tauri.conf.json`).

- **Planned change, old key still safe:** make a new pair (`npx tauri signer generate`), put the new
  public key in `tauri.conf.json`, and publish that one release **signed with the old key**. Only
  after most people have it, replace the two secrets with the new key. A desktop that skipped the
  release in between must be updated by hand.
- **Key lost:** no update can reach installed desktops. Publish with a new pair and tell people to
  download the installer once.
- **Key stolen:** whoever has it still needs to get a file into this repository's releases, as the
  app downloads updates only from there. Secure the GitHub account first (sessions, tokens, 2FA),
  look through recent releases and their files, then do the planned change at once.

After changing the secrets, run **Check updater signing key** by hand. It must pass before the next
release: it proves that the secrets match the public key in `tauri.conf.json`.

### Android key (`ANDROID_KEYSTORE_*`, `ANDROID_KEY_*`)

Android installs an update only over an app signed with the same key, and the in-app updater checks
that too (`UpdateSigners.kt`). There is no way around it: with a new key, people must uninstall the
app, which deletes its accounts, and install the new one. Use Sync Devices to move the accounts to
another device first. So keep an offline backup of the keystore and its passwords, and replace the
key only when it was stolen.

### Apple certificate (`APPLE_CERTIFICATE*`)

Certificates expire and can be replaced freely. macOS may ask once for permission to use the saved
sign-ins, because the Keychain ties them to the app's signature. The iPhone build is not signed here:
SideStore signs it with each person's own Apple account.

### GitHub access

If the GitHub account or a token may be compromised, treat every key above as stolen.
