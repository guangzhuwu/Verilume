#!/usr/bin/env python3
"""Answer, for a release tag: assets, signatures, manifests and account-blocked channels.

Usage:

    python3 scripts/release_readiness.py --tag v0.27.0

Without --tag the latest GitHub release is used. No credentials are read; public APIs are
queried unauthenticated, so a channel that needs an owner account shows up as blocked with
the exact action and secret or variable that closes it.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import urllib.error
import urllib.request
from pathlib import Path

from check_manifests import (
    REPO,
    ROOT,
    USER_AGENT,
    Release,
    fetch_latest_release,
    fetch_release,
    parse_manifests,
    release_from_data,
    validate_manifests,
)


def fetch(
    url: str,
    method: str = "GET",
    payload: dict | None = None,
    accept: str = "application/json",
) -> tuple[int, bytes]:
    headers = {"User-Agent": USER_AGENT, "Accept": accept}
    data = None
    if payload is not None:
        data = json.dumps(payload).encode("utf-8")
        headers["Content-Type"] = "application/json"
    request = urllib.request.Request(url, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            return response.status, response.read()
    except urllib.error.HTTPError as error:
        return error.code, b""
    except Exception as error:  # noqa: BLE001 - one unreachable channel must not hide the rest
        return 0, str(error).encode("utf-8", "replace")


def fetch_json(
    url: str,
    method: str = "GET",
    payload: dict | None = None,
    accept: str = "application/json",
) -> tuple[int, object | None]:
    status, body = fetch(url, method=method, payload=payload, accept=accept)
    if status != 200:
        return status, None
    try:
        return status, json.loads(body.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError):
        return status, None


def raw_text(url: str) -> tuple[int, str]:
    status, body = fetch(url, accept="text/plain")
    return status, body.decode("utf-8", "replace")


def channel(
    name: str,
    status: str,
    detail: str,
    blocked: bool = False,
    owner_action: str = "",
) -> dict:
    return {
        "name": name,
        "status": status,
        "detail": detail,
        "blocked_on_account": blocked,
        "owner_action": owner_action,
    }


def check_aur(version: str) -> dict:
    status, data = fetch_json("https://aur.archlinux.org/rpc/v5/info?arg=verilume-bin")
    if status != 200 or not isinstance(data, dict):
        return channel("AUR", "error", f"AUR RPC returned HTTP {status}")
    results = data.get("results") or []
    if not results:
        return channel(
            "AUR",
            "blocked",
            f"AUR RPC resultcount: {data.get('resultcount', 0)}",
            True,
            "create an AUR account with an SSH key, submit verilume-bin, set secret "
            "AUR_SSH_PRIVATE_KEY and repository variable AUR_PUBLISH=true",
        )
    found = str(results[0].get("Version", ""))
    if found == version:
        return channel("AUR", "ok", f"AUR has verilume-bin {found}")
    return channel(
        "AUR",
        "stale",
        f"AUR has verilume-bin {found}, release is {version}",
        True,
        "run the aur workflow with secret AUR_SSH_PRIVATE_KEY and AUR_PUBLISH=true",
    )


def homebrew_channel(kind: str, path: str, version: str) -> dict:
    repo_status, _ = fetch_json("https://api.github.com/repos/guangzhuwu/homebrew-tap")
    name = f"Homebrew {kind}"
    if repo_status != 200:
        return channel(
            name,
            "blocked",
            f"guangzhuwu/homebrew-tap API returned {repo_status}",
            True,
            "create the public repository guangzhuwu/homebrew-tap and push "
            "packaging/homebrew-tap/ (formula, cask and update workflow)",
        )
    status, text = raw_text(f"https://raw.githubusercontent.com/guangzhuwu/"
                            f"homebrew-tap/HEAD/{path}")
    if status != 200:
        return channel(
            name,
            "blocked",
            f"guangzhuwu/homebrew-tap/{path} is missing",
            True,
            f"push packaging/homebrew-tap/{path} to the tap",
        )
    match = re.search(r'version\s+"([^"]+)"', text)
    found = match.group(1) if match else "unknown"
    if found == version:
        return channel(name, "ok", f"tap {path} has version {found}")
    return channel(
        name,
        "stale",
        f"tap {path} has version {found}, release is {version}",
        False,
        "wait for the tap's update workflow or run it by hand",
    )


def check_scoop(version: str) -> dict:
    status, _ = fetch_json("https://api.github.com/repos/guangzhuwu/scoop-verilume")
    if status != 200:
        return channel(
            "Scoop bucket",
            "blocked",
            f"guangzhuwu/scoop-verilume API returned {status}",
            True,
            "create the public repository guangzhuwu/scoop-verilume from "
            "packaging/scoop-bucket/ (bucket manifest, README and install-test workflow)",
        )
    raw_status, text = raw_text("https://raw.githubusercontent.com/guangzhuwu/"
                                "scoop-verilume/HEAD/bucket/verilume.json")
    if raw_status != 200:
        return channel("Scoop bucket", "stale", "bucket/verilume.json is missing")
    try:
        found = str(json.loads(text).get("version", "unknown"))
    except json.JSONDecodeError:
        found = "unknown"
    if found == version:
        return channel("Scoop bucket", "ok", f"bucket/verilume.json has version {found}")
    return channel(
        "Scoop bucket",
        "stale",
        f"bucket/verilume.json has version {found}, release is {version}",
    )


def check_winget(version: str) -> dict:
    path = f"manifests/g/guangzhuwu/Verilume/{version}"
    url = f"https://api.github.com/repos/microsoft/winget-pkgs/contents/{path}"
    status, data = fetch_json(url)
    if status == 200:
        count = len(data) if isinstance(data, list) else 0
        return channel(
            "winget",
            "ok",
            f"microsoft/winget-pkgs {path} returned {count} manifest file(s)",
        )
    return channel(
        "winget",
        "blocked",
        f"microsoft/winget-pkgs contents API returned {status} for {path}",
        True,
        f"open a pull request to microsoft/winget-pkgs adding packaging/winget/* at "
        f"{path}/ (set secret WINGET_TOKEN for later versions)",
    )


def check_crates(version: str) -> dict:
    status, data = fetch_json("https://crates.io/api/v1/crates/verilume")
    if status == 404:
        return channel(
            "crates.io",
            "blocked",
            "https://crates.io/api/v1/crates/verilume returned 404",
            True,
            "publish the first version to crates.io from an owner account and set "
            "repository variable CRATES_IO_PUBLISH=true",
        )
    if status != 200 or not isinstance(data, dict):
        return channel("crates.io", "error", f"crates.io API returned HTTP {status}")
    crate = data.get("crate") or {}
    versions = {item.get("num") for item in data.get("versions", []) if isinstance(item, dict)}
    found = str(crate.get("max_version", ""))
    if version in versions or found == version:
        return channel("crates.io", "ok", f"crate verilume has version {version}")
    return channel(
        "crates.io",
        "stale",
        f"crate verilume max_version is {found or 'unknown'}, release is {version}",
        True,
        "run the crates-io workflow with CRATES_IO_PUBLISH=true",
    )


def check_vscode(version: str) -> dict:
    payload = {
        "filters": [
            {
                "criteria": [{"filterType": 7, "value": "guangzhuwu.verilume"}],
                "pageNumber": 1,
                "pageSize": 1,
                "sortBy": 0,
                "sortOrder": 0,
            }
        ],
        "flags": 914,
    }
    url = "https://marketplace.visualstudio.com/_apis/public/gallery/extensionquery"
    status, data = fetch_json(
        url,
        method="POST",
        payload=payload,
        accept="application/json;api-version=7.2-preview.1",
    )
    if status == 200 and isinstance(data, dict):
        results = data.get("results") or []
        extensions = results[0].get("extensions") or [] if results else []
        if not extensions:
            return channel(
                "VS Code Marketplace",
                "blocked",
                "Marketplace extensionquery returned 0 extensions for guangzhuwu.verilume",
                True,
                "create publisher guangzhuwu at marketplace.visualstudio.com/manage and set "
                "secret VSCE_PAT",
            )
        found = [
            str(item.get("version", ""))
            for item in extensions[0].get("versions", [])
            if isinstance(item, dict)
        ]
        if version in found:
            return channel(
                "VS Code Marketplace",
                "ok",
                f"Marketplace has guangzhuwu.verilume {version}",
            )
        return channel(
            "VS Code Marketplace",
            "stale",
            f"Marketplace has guangzhuwu.verilume versions {found}, release is {version}",
            True,
            "run vscode-publish.yml with secret VSCE_PAT",
        )
    return channel("VS Code Marketplace", "error", f"Marketplace query returned HTTP {status}")


def check_openvsx(version: str) -> dict:
    status, data = fetch_json("https://open-vsx.org/api/guangzhuwu/verilume")
    if status == 404:
        return channel(
            "Open VSX",
            "blocked",
            "https://open-vsx.org/api/guangzhuwu/verilume returned 404",
            True,
            "sign the publisher agreement, create the guangzhuwu namespace and set secret "
            "OVSX_PAT",
        )
    if status != 200 or not isinstance(data, dict):
        return channel("Open VSX", "error", f"Open VSX API returned HTTP {status}")
    found = str(data.get("version", "unknown"))
    if found == version:
        return channel("Open VSX", "ok", f"Open VSX has guangzhuwu.verilume {found}")
    return channel(
        "Open VSX",
        "stale",
        f"Open VSX has version {found}, release is {version}",
        True,
        "run vscode-publish.yml with secret OVSX_PAT",
    )


def check_github_repo(release: dict | None) -> list[dict]:
    status, data = fetch_json(f"https://api.github.com/repos/{REPO}")
    repo = data if isinstance(data, dict) else {}
    if status != 200:
        return [
            channel("GitHub releases", "error", f"repository API returned HTTP {status}"),
            channel("GitHub issues", "error", f"repository API returned HTTP {status}"),
        ]
    entries = []
    if release is None:
        entries.append(channel("GitHub releases", "missing", "no release for this tag"))
    else:
        published = str(release.get("published_at", ""))[:10]
        count = len(release.get("assets", []))
        entries.append(
            channel(
                "GitHub releases",
                "ok",
                f"{release.get('tag_name')} published "
                f"{published or 'unknown'} with {count} asset(s)",
            )
        )
    if repo.get("has_issues"):
        entries.append(channel("GitHub issues", "ok", "repository issues are enabled"))
    else:
        entries.append(
            channel(
                "GitHub issues",
                "blocked",
                "repository API has_issues: false",
                True,
                "enable Issues in the repository settings (owner account action)",
            )
        )
    if repo.get("has_discussions"):
        entries.append(channel("GitHub Discussions", "ok", "discussions are enabled"))
    else:
        entries.append(
            channel(
                "GitHub Discussions",
                "blocked",
                "repository API has_discussions: false",
                True,
                "enable Discussions in the repository settings (owner account action)",
            )
        )
    return entries


def gather_state(root: Path, tag: str) -> tuple[dict, bool]:
    fetch_error = ""
    try:
        data = fetch_release(tag)
    except Exception as error:  # noqa: BLE001 - a rate limit or network fault is reported
        data = None
        fetch_error = str(error)
    if data is None:
        release = Release(
            tag=tag,
            version=tag[1:] if tag.startswith("v") else tag,
            error=fetch_error or f"release {tag} does not exist",
        )
    else:
        release = release_from_data(data)
    checks = parse_manifests(root)
    validate_manifests(checks, release)
    manifest_states = [
        {
            "path": check.path,
            "version": check.version or "unknown",
            "ok": not check.errors,
            "detail": check.detail,
            "errors": check.errors,
        }
        for check in checks
    ]

    assets = []
    all_names = release.names
    if data is not None:
        for asset in data.get("assets", []):
            name = asset["name"]
            if name.endswith(".sig"):
                continue
            assets.append(
                {
                    "name": name,
                    "size": asset.get("size"),
                    "signed": (name + ".sig") in all_names,
                }
            )
    signed_count = sum(1 for asset in assets if asset["signed"])

    channels = []
    channels.extend(check_github_repo(data))
    channels.append(check_aur(release.version))
    channels.append(
        homebrew_channel("tap", "Formula/verilume.rb", release.version)
    )
    channels.append(
        homebrew_channel("cask", "Casks/verilume-app.rb", release.version)
    )
    channels.append(check_scoop(release.version))
    channels.append(check_winget(release.version))
    channels.append(check_crates(release.version))
    channels.append(check_vscode(release.version))
    channels.append(check_openvsx(release.version))

    state = {
        "tag": tag,
        "version": release.version,
        "release_error": release.error,
        "published_at": str((data or {}).get("published_at", "")),
        "assets": assets,
        "signing": {
            "signed_count": signed_count,
            "asset_count": len(assets),
            "all_signed": bool(assets) and signed_count == len(assets),
        },
        "manifests": manifest_states,
        "channels": channels,
    }
    ok = (
        data is not None
        and not release.error
        and all(item["ok"] for item in manifest_states)
    )
    return state, ok


def print_text(state: dict) -> None:
    version = state["version"]
    print(f"Release readiness for {state['tag']}")
    if state["release_error"]:
        print(f"Release: missing — {state['release_error']}")
    else:
        published = state["published_at"][:10] or "unknown"
        print(f"Release: {state['tag']} — published {published}")
    assets = state["assets"]
    print(f"Assets ({len(assets)}):")
    if not assets:
        print("  (none)")
    for asset in assets:
        mark = "signed" if asset["signed"] else "unsigned"
        size = f" ({asset['size']:,} bytes)" if asset.get("size") is not None else ""
        print(f"  [{mark}] {asset['name']}{size}")
    signing = state["signing"]
    print(
        f"Signing: {signing['signed_count']} of {signing['asset_count']} assets signed"
    )
    if not signing["all_signed"]:
        print("  signing blocked on owner secret RELEASE_SIGNING_KEY")
    manifests = state["manifests"]
    passed = sum(1 for item in manifests if item["ok"])
    print(f"Manifests ({passed}/{len(manifests)} match {state['tag']}):")
    for item in manifests:
        mark = "OK" if item["ok"] else "FAIL"
        detail = f" — {item['detail']}" if item["detail"] else ""
        print(f"  [{mark}] {item['path']}: version {item['version']}{detail}")
        for error in item["errors"]:
            print(f"      {error}")
    channels = state["channels"]
    blocked = [item for item in channels if item["blocked_on_account"]]
    print(f"Channels ({len(blocked)} blocked on an account):")
    for item in channels:
        print(f"  [{item['status']}] {item['name']} — {item['detail']}")
        if item.get("owner_action"):
            print(f"      needs: {item['owner_action']}")
    print(
        f"Summary: {passed}/{len(manifests)} manifests match, "
        f"{signing['signed_count']}/{signing['asset_count']} assets signed, "
        f"{len(blocked)} channel(s) blocked on an account"
    )


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--tag", help="release tag, e.g. v0.27.0 (default: latest release)")
    parser.add_argument("--root", type=Path, default=ROOT, help="repository root")
    parser.add_argument("--json", action="store_true", help="print the state as JSON")
    args = parser.parse_args(argv)

    tag = args.tag
    if not tag:
        try:
            latest = fetch_latest_release()
        except Exception as error:  # noqa: BLE001
            print(f"could not fetch the latest release: {error}", file=sys.stderr)
            return 2
        tag = latest.get("tag_name")
        if not tag:
            print("latest release has no tag_name", file=sys.stderr)
            return 2
    elif not tag.startswith("v"):
        tag = f"v{tag}"
    state, ok = gather_state(args.root, tag)
    if args.json:
        print(json.dumps(state, indent=2))
    else:
        print_text(state)
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
