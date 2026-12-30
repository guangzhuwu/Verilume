# Distribution status

This table is the single measured answer to "where can Verilume be installed from today?".
Every row names the check that established it and the date it was checked on.

Status values:

- **published**: a person can install it from that channel now, and the named check succeeds.
- **staged**: files or workflows exist in this repository, but the channel is not published yet and the named
  check fails.
- **not started**: no artifact for that channel exists yet.

| Channel | Status | Check that establishes it | Date checked |
| --- | --- | --- | --- |
| GitHub releases | published | GitHub releases API returned one release, `v0.27.0` (published 2026-12-23) | 2026-12-30 |
| AppImage and zsync | published | `verilume-linux-x64.AppImage` and `.AppImage.zsync` are assets of `v0.27.0` | 2026-12-30 |
| deb | published | `verilume-linux-x64.deb` is an asset of `v0.27.0` | 2026-12-30 |
| rpm | published | `verilume-linux-x64.rpm` is an asset of `v0.27.0` | 2026-12-30 |
| AUR | staged | AUR RPC `info?arg=verilume-bin` returned `resultcount: 0`; `packaging/aur/PKGBUILD` is a template | 2026-12-30 |
| Homebrew cask | staged | `guangzhuwu/homebrew-tap` API returned 404; `packaging/homebrew-tap/Casks/verilume-app.rb` is a template | 2026-12-30 |
| Homebrew tap | staged | `guangzhuwu/homebrew-tap` API returned 404; `packaging/homebrew-tap/Formula/verilume.rb` is a template | 2026-12-30 |
| Scoop bucket | staged | `guangzhuwu/scoop-verilume` API returned 404; `packaging/scoop-bucket/bucket/verilume.json` is a template | 2026-12-30 |
| winget | staged | `packaging/winget/` holds schema 1.6.0 manifests; submitting is an owner action: open a pull request to `microsoft/winget-pkgs` adding `manifests/g/guangzhuwu/Verilume/0.27.0/` (contents API returned 404) | 2026-12-30 |
| crates.io | staged | `https://crates.io/api/v1/crates/verilume` returned 404; the `crates-io` workflow is gated on `CRATES_IO_PUBLISH` | 2026-12-30 |
| crates.io (`verilume-repair`) | staged | `cargo package --allow-dirty --no-verify` succeeds for the engine crate; publishing it is an owner action (crates.io credentials and the first version), not performed by this repository change | 2026-12-30 |
| VS Code Marketplace | staged | Marketplace `extensionquery` returned 0 extensions for `guangzhuwu.verilume`; `verilume-vscode.vsix` is a `v0.27.0` asset | 2026-12-30 |
| Open VSX | staged | `https://open-vsx.org/api/guangzhuwu/verilume` returned 404 | 2026-12-30 |
| GitHub issues | not started | Repository API returned `has_issues: false` | 2026-12-30 |
| GitHub Discussions | not started | Repository API returned `has_discussions: false` | 2026-12-30 |

## Evidence that closes each dependency

These are the checks a change must be able to run before a staged channel moves to **published**. They are
evidence, not plans: until the check succeeds and the table row above is updated with its date, the channel is
not presented as installable.

| Dependency | Evidence that closes it |
| --- | --- |
| Release signing key (`RELEASE_SIGNING_KEY`) | `gh secret list` shows the secret; a tagged release carries `<asset>.sig` files and `SHA256SUMS.txt.sig`; the updater verifies an asset and reports the active key id from `packaging/release-keyring.txt` |
| Apple developer identity and notarization | `codesign --verify --deep --strict Verilume.app` and `spctl -a -vv Verilume.app` report `accepted, Notarized Developer ID`; `xcrun stapler validate Verilume.app` succeeds; the release workflow log shows the notarization step |
| Windows code-signing certificate | `signtool verify /pa verilume.exe` and `signtool verify /pa verilume-setup-windows-x64.exe` succeed and report a valid Authenticode signature |
| crates.io publication | First version published by hand, then `https://crates.io/api/v1/crates/verilume` returns 200 with the release version, the trusted publishing configuration names `guangzhuwu/Verilume` and `build.yml`, and the `crates-io` job log shows a successful publish |
| `verilume-repair` publication | The owner publishes the engine crate first, then `https://crates.io/api/v1/crates/verilume-repair` returns 200 with the release version and the published package carries the documented metadata |
| Homebrew tap and cask | `https://api.github.com/repos/guangzhuwu/homebrew-tap` returns 200, its update workflow has refreshed both manifests to the latest release, and its install test passes on macOS and Linux |
| Scoop bucket | `https://api.github.com/repos/guangzhuwu/scoop-verilume` returns 200, its Excavator workflow updated `bucket/verilume.json` to the latest release, and its install test installs and runs Verilume |
| AUR `verilume-bin` | `AUR_PUBLISH` is `true` and `AUR_SSH_PRIVATE_KEY` is set; the `aur` workflow push step succeeds; AUR RPC `info?arg=verilume-bin` returns `resultcount: 1` with the release version |
| winget package | A pull request to `microsoft/winget-pkgs` adding `manifests/g/guangzhuwu/Verilume/<version>/` with the manifest from `packaging/winget/` is merged; the contents API for `manifests/g/guangzhuwu/Verilume` returns 200; `WINGET_TOKEN` is set and the `winget` job updates the package |
| VS Code Marketplace | The `guangzhuwu` publisher exists, `VSCE_PAT` is set, `vscode-publish.yml` publishes without skipping, and Marketplace `extensionquery` returns the release version |
| Open VSX | The `guangzhuwu` namespace exists, `OVSX_PAT` is set, `vscode-publish.yml` publishes without skipping, and `https://open-vsx.org/api/guangzhuwu/verilume` returns 200 with the release version |
| GitHub issues | Repository setting Issues is enabled and `GET /repos/guangzhuwu/Verilume` returns `has_issues: true`; the issue template chooser loads and `.github/ISSUE_TEMPLATE/` choices appear |

## Intake while issues are disabled

`.github/ISSUE_TEMPLATE/` and the pull-request template are present, but the repository setting leaves issues and
discussions disabled (`has_issues: false`, `has_discussions: false`, checked 2026-12-30). Until the owner enables
issues, no public bug tracker is advertised: vulnerability reports go through
[SECURITY.md](SECURITY.md#reporting-a-vulnerability), and other reports wait for the issue tracker to be enabled.
