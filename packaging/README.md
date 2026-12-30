# Packaging

The release workflow (`.github/workflows/build.yml`) builds these from the release binaries:

| File | Built by | What it is |
| --- | --- | --- |
| `verilume-setup-windows-x64.exe` | `installer/verilume.iss` (Inno Setup) | Windows installer with "Open with" and the Explorer menu |
| `verilume-linux-x64.deb` | `linux/build-deb.sh` | Debian / Ubuntu package: `/usr/bin/verilume`, `verilume-cli`, menu entry, icon |
| `verilume-linux-x64.rpm` | `linux/build-rpm.sh` | The same as an rpm package for Fedora, RHEL / Alma / Rocky 10 and openSUSE Tumbleweed (the binaries need glibc 2.35, so not RHEL 9 or Leap 15); the window libraries are required by soname, so one package fits all of them |
| `verilume-linux-x64.AppImage` | `linux/build-appimage.sh` | One file that runs on most Linux systems |
| `verilume-linux-x64.AppImage.zsync` | `linux/build-appimage.sh` | Lets AppImageUpdate and similar tools update the AppImage by downloading only what changed (the AppImage carries `gh-releases-zsync` update information) |
| `verilume-macos-arm64.app.zip`, `…-x64.app.zip` | `macos/build-app.sh` | `Verilume.app` for the Applications folder (ad-hoc signed, not notarized) |
| `verilume-vscode.vsix` | `vscode/` (`vsce package`) | The VS Code extension "Open in Verilume", for installing by hand |
| `SHA256SUMS.txt` | the release job | Checksums of all files |

`linux/verilume.desktop` is the menu entry (also in the Linux tarball, with `icon-256.png`). The
window's app id is `verilume`, so desktops match it to this entry.

`linux/io.github.guangzhuwu.verilume.metainfo.xml` is the AppStream metadata (summary, description,
screenshots) that software centres and the AppImage catalog show; `linux/metainfo.sh` adds the
newest releases from `CHANGELOG.md` and the AppImage and `.deb` scripts install it. Its
screenshots are PNGs at `docs/img/appstream/` (written by `scripts/build-site.py` with the
site's screenshots), so they go live with the website. The AppImage carries it as
`io.github.guangzhuwu.verilume.appdata.xml`: the catalog reads the summary only from an
`.appdata.xml` file, and its test fails on any `appstreamcli validate-tree` warning, which a
file name other than the id would give. Check it with
`appstreamcli validate --no-net packaging/linux/io.github.guangzhuwu.verilume.metainfo.xml`
(Ubuntu 22.04's appstreamcli is the oldest that matters: it does not know `<developer>` or a
`vcs-browser` link).

`winget/` holds the winget manifests for `guangzhuwu.Verilume` (version, installer and en-US
locale files, schema `1.6.0`). They are staged, not submitted: the first version is an owner
action — open a pull request adding `packaging/winget/*` under
`manifests/g/guangzhuwu/Verilume/<version>/` in `microsoft/winget-pkgs`. After that merges, the
release workflow's winget job updates later versions when the secret `WINGET_TOKEN` is set.

## Checking manifests and release readiness

`python3 scripts/check_manifests.py` needs no credentials: it reads the GitHub release named by
the manifests and its `SHA256SUMS.txt`, parses `packaging/aur/PKGBUILD`, regenerates `.SRCINFO`
(matching `makepkg`'s format, and using `makepkg --printsrcinfo` when available), checks the
Homebrew formula and cask URL/sha256 entries, the Scoop JSON and the winget schema, and prints the
version each manifest validated against. A mismatch fails naming the manifest and the asset.
`.github/workflows/manifests.yml` runs this on main and pull requests in an Arch container.
Pass `--root DIR` to check a copy, or `--tag vX.Y.Z` to require a particular release.

`python3 scripts/release_readiness.py --tag vX.Y.Z` answers, for one tag: which assets exist and
which are signed, which manifests match it, and which channels are blocked on an owner account
with the exact variable or secret that closes each (`--json` prints the same state as JSON).

## Publish checklist

The release workflow runs most of these steps when a tag is pushed; each step below names the
evidence that proves it happened.

1. **Tag** — bump the version in `Cargo.toml`, `installer/verilume.iss` and
   `scripts/build-site.py`, add the release to `CHANGELOG.md`, run
   `python3 scripts/build-site.py --no-images`, and commit. Create
   `git tag -a vX.Y.Z -m "Verilume X.Y.Z"` and push it with `git push origin vX.Y.Z`.
   *Evidence:* `git rev-parse vX.Y.Z` equals `git rev-parse HEAD`, and
   `git ls-remote origin refs/tags/vX.Y.Z` returns the same commit.
2. **Build** — pushing the tag runs `.github/workflows/build.yml` on windows-x64, linux-x64,
   macos-arm64 and macos-x64, produces every asset in the table above, and creates the GitHub
   release. *Evidence:* `gh run list --workflow build.yml --branch vX.Y.Z` shows a successful run;
   `python3 scripts/release_readiness.py --tag vX.Y.Z` lists all expected asset names.
3. **Sign** — the `Sign release assets` step needs the repository secret `RELEASE_SIGNING_KEY`.
   It writes `<asset>.sig` for every asset, regenerates `SHA256SUMS.txt` including the
   signatures, writes `SHA256SUMS.txt.sig`, and refuses an unsigned release on
   `guangzhuwu/Verilume`. *Evidence:* the step log says `unsigned=false`;
   `python3 scripts/release_readiness.py --tag vX.Y.Z` reports `Signing: N of N assets signed`;
   the release asset list contains the matching `.sig` files and `SHA256SUMS.txt.sig`.
4. **Upload with digests and signatures** — the `release` job uploads all assets and signatures
   with `gh release create`. *Evidence:* download the assets and `SHA256SUMS.txt` into one
   directory and run `sha256sum -c SHA256SUMS.txt` (every line reports `OK`);
   `SHA256SUMS.txt.sig` and the `.sig` files are present beside their assets and verify against
   the bundled keyring in an update download; `python3 scripts/check_manifests.py` reports every
   manifest matching this release.
5. **Publish notes** — add the hand-written `## What's new in X.Y.Z` section to the release body
   under the generated **Assets in this release:** line (and never hide an **unsigned build:**
   line if one appears). *Evidence:* `gh release view vX.Y.Z --json body -q .body` contains both
   the assets line and the What's new heading, and the in-app "What's new" view shows that
   section.
6. **Verify from a clean machine** — on a machine or VM with no build tree, download the
   installer/archive from the public release URL, verify its checksum and signature, install and
   run it, and open the update dialog. *Evidence:* `verilume --version` prints `Verilume X.Y.Z`,
   `verilume-cli --version` prints `verilume-cli X.Y.Z`, the `sha256sum -c` lines all pass, the
   update dialog verifies the release signature instead of reporting it unauthenticated, and
   `python3 scripts/release_readiness.py --tag vX.Y.Z` reports `5/5 manifests match` plus the
   channels that are still blocked on an owner account (use `DISTRIBUTION.md` to update any row
   that became published).

## Scoop and Homebrew

`scoop-bucket/` and `homebrew-tap/` are templates for the planned repositories
`guangzhuwu/scoop-verilume` and `guangzhuwu/homebrew-tap`. They are not published yet. Once those
repositories exist they keep themselves up to date, so the copies here are only where they
started:

- **Scoop**: the repository is made from the template `ScoopInstaller/BucketTemplate`, with
  `bucket/verilume.json`, `README.md` and `.github/workflows/install-test.yml` from here (and the
  template's `bucket/app-name.json.template` removed). The template's Excavator workflow checks
  for a new release every four hours and updates the manifest from the release's
  `SHA256SUMS.txt`; the install test installs Verilume with a fresh Scoop and runs it.
  `scoop bucket add verilume https://github.com/guangzhuwu/scoop-verilume`, then
  `scoop install verilume/verilume`.
- **Homebrew**: `Formula/verilume.rb` installs the release binaries (macOS arm64 and x64, Linux
  x64; Homebrew does not quarantine them, so macOS opens them without the unsigned-app warning),
  `Casks/verilume-app.rb` the macOS app (a name of its own, so `brew uninstall verilume` is not
  ambiguous). The update workflow brings both to the latest release every six hours
  (`.github/update.py` takes the checksums from `SHA256SUMS.txt`); the test workflow installs
  both on macOS and the formula on Linux. `brew install guangzhuwu/tap/verilume` or
  `brew install --cask guangzhuwu/tap/verilume-app`.

## AUR

`verilume-bin` has not been submitted to the AUR yet. `aur/PKGBUILD` is the template for it:
besides the two binaries and the license it installs the desktop entry, the icon and the docs,
and it lists the window-system libraries the binary loads at run time. The workflow
`.github/workflows/aur.yml` sets its version and checksums after each release (or by hand from
the Actions tab), builds it in an Arch Linux container, installs it and runs `verilume-cli`, so
every release is checked on Arch. It pushes to the AUR only when the repository variable
`AUR_PUBLISH` is `true` and the secret `AUR_SSH_PRIVATE_KEY` holds the key of an AUR account that
may push to `verilume-bin`. To set that up:

1. Make an account on [aur.archlinux.org](https://aur.archlinux.org/register) and add the public
   half of an SSH key (`ssh-keygen -t ed25519 -f aur -C verilume-aur`) under *My Account*.
2. Submit `verilume-bin` to the AUR (only a maintainer can add co-maintainers afterwards).
3. `gh secret set AUR_SSH_PRIVATE_KEY < aur` and `gh variable set AUR_PUBLISH --body true`, then
   run the `aur` workflow by hand once.

## Building without Parquet and Arrow

The Parquet and Arrow stack is the optional `parquet` Cargo feature (in the default features). A
build without it is a light artifact for machines that never open those tables:

```
cargo build --release --no-default-features --bins
```

Measured 2026-12-30 on the Apple M5 desktop (macOS arm64, Verilume 0.27.0, release profile):

| binary | default build | `--no-default-features` |
| --- | --- | --- |
| `verilume` | 41,241,296 bytes | 32,448,384 bytes |
| `verilume-cli` | 19,110,896 bytes | 10,267,232 bytes |
| `verilume-bench` | 3,199,872 bytes | 3,199,504 bytes |

What is lost: Parquet and Arrow files open nowhere — no table tab or File → Parquet / Arrow file
info… window in the GUI, and `verilume-cli parquet FILE` exits 2 with "This Verilume was built
without Parquet and Arrow support (the parquet Cargo feature)." The four Parquet/Arrow self-test
steps skip with "built without the parquet feature"; the rest of the self-test passed (492 passed,
0 failed, 53 skipped, the other 49 skips being screenshot and platform steps). Every other format
and feature (text, JSON Lines, CSV, SQLite, search, replace, repair, ledger) stays.

The light artifact has a budget in `bench/gate/thresholds.json`: `light_binary_bytes` has an
absolute `max` of 34,000,000 (about 1.05× the measured `verilume` size). A window run of a light
build reports `light_binary_bytes` beside `binary_bytes`; an absolute cap is judged even when the
baseline never named the key, so the ceiling holds the first time a light build is gated. A default
build never reports `light_binary_bytes`, so the committed GUI baseline does not carry it.

## VS Code extension

`vscode/` is the extension "Open in Verilume": Open in Verilume in the Explorer, on a tab and in the
editor (at the caret's line), Open Folder in Verilume, and an offer to open files over 50 MB in
Verilume. It finds Verilume where the installers and package managers put it, or uses the
`verilume.path` setting. Plain JavaScript, no build step; `find.js` (where Verilume is) has unit
tests: `cd packaging/vscode && node --test test/*.test.js`. CI packages it on every change and
the release carries `verilume-vscode.vsix` (install with `code --install-extension`).

The extension has not been published to a marketplace yet. Publishing it is done by hand, once a
publisher exists (its id must be `guangzhuwu`, as in `package.json`, or change `publisher`
there):

1. **VS Code Marketplace**: create the publisher at
   [marketplace.visualstudio.com/manage](https://marketplace.visualstudio.com/manage), make a
   personal access token in Azure DevOps with the *Marketplace → Manage* scope, then in
   `packaging/vscode`: `npx @vscode/vsce login guangzhuwu` and `npx @vscode/vsce publish`.
2. **Open VSX** (VSCodium, Cursor, Windsurf): sign in at [open-vsx.org](https://open-vsx.org) with
   GitHub, sign the publisher agreement, create the `guangzhuwu` namespace and a token, then
   `npx ovsx publish verilume-vscode.vsix -p <token>`.

A new version: raise `version` in `package.json`, add it to `CHANGELOG.md`, publish again.
