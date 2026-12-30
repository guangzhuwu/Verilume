#!/usr/bin/env python3
"""Validate every release manifest in packaging/ against the release it names.

Run without credentials:

    python3 scripts/check_manifests.py

The manifests name the release they belong to; the check fetches that release's assets and
SHA256SUMS.txt, parses PKGBUILD and regenerates its .SRCINFO, and checks the Homebrew
formula and cask, Scoop JSON and winget manifests. Pass --root to check a copy, --tag to
require a particular release, or --release-json/--sums for a local fixture.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import urllib.error
import urllib.request
from dataclasses import dataclass, field
from pathlib import Path

try:
    import yaml
except ImportError:  # pragma: no cover - the CI container installs python-yaml
    yaml = None

ROOT = Path(__file__).resolve().parent.parent
REPO = "guangzhuwu/Verilume"
USER_AGENT = "verilume-manifest-check"
SHA256_RE = re.compile(r"^[0-9a-f]{64}$")
ASSET_URL_RE = re.compile(
    rf"^https://github\.com/{re.escape(REPO)}/releases/download/v([^/]+)/([^/]+)$"
)
LOCALE_RE = re.compile(r"^([a-zA-Z]{2,3}|[iI]-[a-zA-Z]+|[xX]-[a-zA-Z]{1,8})(-[a-zA-Z]{1,8})*$")
PACKAGE_ID_RE = re.compile(
    r'^[^\.\s\\/:\*\?"<>\|\x01-\x1f]{1,32}(\.[^\.\s\\/:\*\?"<>\|\x01-\x1f]{1,32}){1,7}$'
)
MANIFEST_VERSION_RE = re.compile(r"^(0|[1-9][0-9]{0,3})\.[0-9]+\.[0-9]+$")
URL_RE = re.compile(r"^([Hh][Tt][Tt][Pp][Ss]?)://.+$")

# Fixed order used by makepkg's write_srcinfo_content (scripts/libmakepkg/srcinfo.sh).
GLOBAL_SINGLE = ["pkgdesc", "pkgver", "pkgrel", "epoch", "url", "install", "changelog"]
GLOBAL_MULTI = [
    "arch",
    "groups",
    "license",
    "checkdepends",
    "makedepends",
    "depends",
    "optdepends",
    "provides",
    "conflicts",
    "replaces",
    "noextract",
    "options",
    "backup",
    "source",
    "validpgpkeys",
    "cksums",
    "md5sums",
    "sha1sums",
    "sha224sums",
    "sha256sums",
    "sha384sums",
    "sha512sums",
    "b2sums",
]
ARCH_MULTI = [
    "source",
    "provides",
    "conflicts",
    "depends",
    "replaces",
    "optdepends",
    "makedepends",
    "checkdepends",
    "cksums",
    "md5sums",
    "sha1sums",
    "sha224sums",
    "sha256sums",
    "sha384sums",
    "sha512sums",
    "b2sums",
]


@dataclass
class Release:
    tag: str
    version: str
    names: set[str] = field(default_factory=set)
    sums: dict[str, str] = field(default_factory=dict)
    error: str = ""


def github_json(url: str) -> dict:
    request = urllib.request.Request(
        url, headers={"User-Agent": USER_AGENT, "Accept": "application/vnd.github+json"}
    )
    with urllib.request.urlopen(request, timeout=30) as response:
        return json.load(response)


def fetch_release(tag: str) -> dict | None:
    try:
        return github_json(f"https://api.github.com/repos/{REPO}/releases/tags/{tag}")
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return None
        raise


def fetch_latest_release() -> dict:
    return github_json(f"https://api.github.com/repos/{REPO}/releases/latest")


def download_asset(asset: dict) -> str:
    url = asset.get("url") or asset["browser_download_url"]
    request = urllib.request.Request(
        url, headers={"User-Agent": USER_AGENT, "Accept": "application/octet-stream"}
    )
    with urllib.request.urlopen(request, timeout=60) as response:
        return response.read().decode("utf-8")


def parse_sums(text: str) -> dict[str, str]:
    sums: dict[str, str] = {}
    for raw in text.splitlines():
        line = raw.strip()
        if not line:
            continue
        parts = line.split()
        if len(parts) != 2:
            raise ValueError(f"malformed SHA256SUMS line: {raw!r}")
        digest, name = parts[0].lower(), parts[1].lstrip("*")
        if not SHA256_RE.match(digest):
            raise ValueError(f"bad digest for {name}: {digest!r}")
        if name in sums:
            raise ValueError(f"duplicate SHA256SUMS entry for {name}")
        sums[name] = digest
    return sums


def release_from_data(data: dict, sums_path: Path | None = None) -> Release:
    actual_tag = data.get("tag_name", "")
    version = actual_tag[1:] if actual_tag.startswith("v") else actual_tag
    names = {asset["name"] for asset in data.get("assets", [])}
    release = Release(tag=actual_tag, version=version, names=names)
    if sums_path is not None:
        release.sums = parse_sums(sums_path.read_text(encoding="utf-8"))
    else:
        sums_asset = next(
            (asset for asset in data.get("assets", []) if asset["name"] == "SHA256SUMS.txt"),
            None,
        )
        if sums_asset is None:
            release.error = f"release {actual_tag} has no SHA256SUMS.txt asset"
        else:
            try:
                release.sums = parse_sums(download_asset(sums_asset))
            except Exception as error:  # noqa: BLE001 - reported as a release error
                release.error = f"could not read SHA256SUMS.txt: {error}"
    return release


def load_release(
    tag: str | None,
    release_json: Path | None,
    sums_path: Path | None,
    latest: bool = False,
) -> Release:
    if release_json is not None:
        data = json.loads(release_json.read_text(encoding="utf-8"))
        if tag and data.get("tag_name") != tag:
            raise SystemExit(
                f"release JSON names {data.get('tag_name')} but {tag} was requested"
            )
    elif tag:
        data = fetch_release(tag)
        if data is None:
            return Release(
                tag=tag,
                version=tag[1:] if tag.startswith("v") else tag,
                error=f"release {tag} does not exist",
            )
    elif latest:
        data = fetch_latest_release()
    else:
        raise ValueError("a tag or release source is required")
    return release_from_data(data, sums_path)


def normalize_ws(value: str) -> str:
    return re.sub(r"\s+", " ", value).strip()


def render_srcinfo(attrs: dict[str, list[str]]) -> str:
    pkgname_values = attrs.get("pkgname") or [""]
    pkgbase_values = attrs.get("pkgbase") or [pkgname_values[0]]
    lines = [f"pkgbase = {pkgbase_values[0]}"]

    def emit(name: str, values: list[str], indent: str = "\t") -> None:
        for value in values:
            lines.append(f"{indent}{name} = {normalize_ws(value)}")

    for name in GLOBAL_SINGLE:
        if attrs.get(name):
            emit(name, attrs[name][:1])
    for name in GLOBAL_MULTI:
        if attrs.get(name):
            emit(name, attrs[name])
    for arch in attrs.get("arch", []):
        if arch == "any":
            continue
        for name in ARCH_MULTI:
            suffix = f"{name}_{arch}"
            if attrs.get(suffix):
                emit(suffix, attrs[suffix])
    lines.append("")
    for pkgname in pkgname_values:
        lines.append(f"pkgname = {pkgname}")
    return "\n".join(lines) + "\n"


PKGBUILD_QUERY = r"""
set -e
source "$1"
pkgname_values=("${pkgname[@]}")
printf 'pkgname\0%s\0' "${pkgname_values[@]}"
printf 'pkgbase\0%s\0' "${pkgbase:-${pkgname_values[0]}}"
for attr in pkgdesc pkgver pkgrel epoch url install changelog; do
  if [[ -n ${!attr+x} ]]; then
    printf '%s\0%s\0' "$attr" "${!attr}"
  fi
done
for attr in arch groups license checkdepends makedepends depends optdepends provides conflicts \
replaces noextract options backup source validpgpkeys cksums md5sums sha1sums sha224sums \
sha256sums sha384sums sha512sums b2sums; do
  if declare -p "$attr" >/dev/null 2>&1; then
    declare -n ref="$attr"
    for value in "${ref[@]}"; do
      printf '%s\0%s\0' "$attr" "$value"
    done
    unset -n ref
  fi
done
"""


def read_pkgbuild(path: Path) -> dict[str, list[str]]:
    bash = shutil.which("bash") or "bash"
    result = subprocess.run(
        [bash, "-c", PKGBUILD_QUERY, "check-pkgbuild", str(path)],
        capture_output=True,
        text=True,
        timeout=30,
    )
    if result.returncode != 0:
        raise ValueError(f"PKGBUILD does not parse: {result.stderr.strip()}")
    fields = result.stdout.split("\0")
    attrs: dict[str, list[str]] = {}
    for index in range(0, len(fields) - 1, 2):
        attrs.setdefault(fields[index], []).append(fields[index + 1])
    return attrs


def makepkg_available() -> bool:
    if not shutil.which("makepkg"):
        return False
    return not hasattr(os, "geteuid") or os.geteuid() != 0


def run_makepkg_srcinfo(pkgbuild: Path) -> str | None:
    if not makepkg_available():
        return None
    with tempfile.TemporaryDirectory() as scratch:
        target = Path(scratch) / "PKGBUILD"
        shutil.copyfile(pkgbuild, target)
        env = dict(os.environ, LC_ALL="C")
        result = subprocess.run(
            ["makepkg", "--printsrcinfo"],
            cwd=scratch,
            capture_output=True,
            text=True,
            timeout=60,
            env=env,
        )
        if result.returncode != 0:
            raise ValueError(f"makepkg --printsrcinfo failed: {result.stderr.strip()}")
        return result.stdout


class Manifest:
    path = ""

    def __init__(self) -> None:
        self.version = ""
        self.errors: list[str] = []
        self.detail = ""

    def fail(self, message: str) -> None:
        self.errors.append(f"{self.path}: {message}")

    def parse(self, root: Path) -> None:
        raise NotImplementedError

    def validate(self, release: Release) -> None:
        raise NotImplementedError

    def check_release_asset(self, release: Release, asset: str, digest: str) -> None:
        if asset not in release.names:
            self.fail(f"release {release.tag} has no asset {asset}")
            return
        expected = release.sums.get(asset)
        if expected is None:
            self.fail(f"release {release.tag} SHA256SUMS.txt has no entry for {asset}")
        elif expected != digest.lower():
            self.fail(
                f"sha256 for {asset} is {digest.lower()}, release has {expected}"
            )


class AurManifest(Manifest):
    path = "packaging/aur/PKGBUILD"

    def __init__(self) -> None:
        super().__init__()
        self.sources: list[tuple[str, str]] = []
        self.sums: list[str] = []

    def parse(self, root: Path) -> None:
        pkgbuild = root / self.path
        if not pkgbuild.is_file():
            self.fail("PKGBUILD not found")
            return
        bash = shutil.which("bash") or "bash"
        syntax = subprocess.run(
            [bash, "-n", str(pkgbuild)], capture_output=True, text=True, timeout=30
        )
        if syntax.returncode != 0:
            self.fail(f"PKGBUILD does not parse: {syntax.stderr.strip()}")
            return
        attrs = read_pkgbuild(pkgbuild)
        self.version = (attrs.get("pkgver") or [""])[0]
        self.sources = []
        for raw in attrs.get("source", []):
            if "::" in raw:
                local, url = raw.split("::", 1)
            else:
                url = raw
                local = raw.rsplit("/", 1)[-1]
            self.sources.append((local, url))
        self.sums = attrs.get("sha256sums", [])
        if len(self.sources) != len(self.sums):
            self.fail(
                f"PKGBUILD has {len(self.sources)} source(s) and "
                f"{len(self.sums)} sha256sums entry/entries"
            )

        srcinfo = root / "packaging/aur/.SRCINFO"
        expected = render_srcinfo(attrs)
        if not srcinfo.is_file():
            self.fail("packaging/aur/.SRCINFO is missing")
        else:
            recorded = srcinfo.read_text(encoding="utf-8")
            if recorded != expected:
                self.fail(".SRCINFO does not match the content regenerated from PKGBUILD")
            else:
                actual = run_makepkg_srcinfo(pkgbuild)
                if actual is not None and actual != recorded:
                    self.fail(".SRCINFO does not match makepkg --printsrcinfo")
                elif actual is not None:
                    self.detail = "PKGBUILD parses; .SRCINFO regenerates identically via makepkg"
                else:
                    self.detail = (
                        "PKGBUILD parses; .SRCINFO regenerates identically "
                        "(makepkg format)"
                    )

    def validate(self, release: Release) -> None:
        if self.version != release.version:
            self.fail(f"version {self.version} does not match release {release.tag}")
        errors_before = len(self.errors)
        matched = 0
        for index, (local, url) in enumerate(self.sources):
            digest = self.sums[index] if index < len(self.sums) else ""
            if not SHA256_RE.match(digest):
                self.fail(f"sha256sums entry for {local} is not a sha256 digest")
                continue
            match = ASSET_URL_RE.match(url)
            if match is None:
                continue
            tag_version, asset = match.group(1), match.group(2)
            if tag_version != self.version:
                self.fail(f"source URL names v{tag_version}, PKGBUILD is {self.version}")
            self.check_release_asset(release, asset, digest)
            matched += 1
        if matched == 0:
            self.fail("PKGBUILD source has no GitHub release asset URL")
        elif self.detail and len(self.errors) == errors_before:
            self.detail += f"; {matched} release asset(s) match"


class FormulaManifest(Manifest):
    path = "packaging/homebrew-tap/Formula/verilume.rb"

    def __init__(self) -> None:
        super().__init__()
        self.entries: list[tuple[str, str]] = []

    def parse(self, root: Path) -> None:
        path = root / self.path
        if not path.is_file():
            self.fail("formula not found")
            return
        text = path.read_text(encoding="utf-8")
        version = re.search(r'^\s*version\s+"([^"]+)"', text, re.M)
        if version is None:
            self.fail("formula has no version line")
            return
        self.version = version.group(1)
        klass = re.search(r"^\s*class\s+(\w+)\s*<\s*Formula\b", text, re.M)
        if klass is None or klass.group(1) != "Verilume":
            self.fail("formula class must be Verilume")
        pattern = re.compile(
            r'url\s+"([^"]+)"\s*\n\s*sha256\s+"([0-9a-f]{64})"'
        )
        matches = pattern.findall(text)
        if len(matches) != 3:
            self.fail(f"formula has {len(matches)} url/sha256 pairs, expected 3")
        for raw_url, digest in matches:
            url = raw_url.replace("#{version}", self.version)
            match = ASSET_URL_RE.match(url)
            if match is None:
                self.fail(f"formula URL does not name a release asset: {url}")
                continue
            tag_version, asset = match.group(1), match.group(2)
            if tag_version != self.version:
                self.fail(f"formula URL names v{tag_version}, formula is {self.version}")
            self.entries.append((asset, digest))

    def validate(self, release: Release) -> None:
        if self.version != release.version:
            self.fail(f"version {self.version} does not match release {release.tag}")
        errors_before = len(self.errors)
        for asset, digest in self.entries:
            self.check_release_asset(release, asset, digest)
        if self.entries and len(self.errors) == errors_before:
            self.detail = f"{len(self.entries)} formula asset(s) match"


class CaskManifest(Manifest):
    path = "packaging/homebrew-tap/Casks/verilume-app.rb"

    def __init__(self) -> None:
        super().__init__()
        self.entries: list[tuple[str, str]] = []

    def parse(self, root: Path) -> None:
        path = root / self.path
        if not path.is_file():
            self.fail("cask not found")
            return
        text = path.read_text(encoding="utf-8")
        version = re.search(r'^\s*version\s+"([^"]+)"', text, re.M)
        if version is None:
            self.fail("cask has no version line")
            return
        self.version = version.group(1)
        cask = re.search(r'^\s*cask\s+"([^"]+)"\s+do\b', text, re.M)
        if cask is None or cask.group(1) != "verilume-app":
            self.fail('cask name must be "verilume-app"')
        arch_match = re.search(
            r'^\s*arch\s+arm:\s*"([^"]+)",\s*intel:\s*"([^"]+)"', text, re.M
        )
        hash_match = re.search(
            r'sha256\s+arm:\s*"([0-9a-f]{64})",\s*\n\s*intel:\s*"([0-9a-f]{64})"', text
        )
        url_match = re.search(r'^\s*url\s+"([^"]+)"', text, re.M)
        if arch_match is None or hash_match is None or url_match is None:
            self.fail("cask is missing its arch map, url or sha256 block")
            return
        arches = {"arm": (arch_match.group(1), hash_match.group(1)),
                  "intel": (arch_match.group(2), hash_match.group(2))}
        raw_url = url_match.group(1)
        for key, (arch, digest) in arches.items():
            url = raw_url.replace("#{version}", self.version).replace("#{arch}", arch)
            match = ASSET_URL_RE.match(url)
            if match is None:
                self.fail(f"cask {key} URL does not name a release asset: {url}")
                continue
            tag_version, asset = match.group(1), match.group(2)
            if tag_version != self.version:
                self.fail(f"cask URL names v{tag_version}, cask is {self.version}")
            self.entries.append((asset, digest))

    def validate(self, release: Release) -> None:
        if self.version != release.version:
            self.fail(f"version {self.version} does not match release {release.tag}")
        errors_before = len(self.errors)
        for asset, digest in self.entries:
            self.check_release_asset(release, asset, digest)
        if self.entries and len(self.errors) == errors_before:
            self.detail = f"{len(self.entries)} cask asset(s) match"


class ScoopManifest(Manifest):
    path = "packaging/scoop-bucket/bucket/verilume.json"

    def __init__(self) -> None:
        super().__init__()
        self.entries: list[tuple[str, str]] = []

    def parse(self, root: Path) -> None:
        path = root / self.path
        if not path.is_file():
            self.fail("Scoop manifest not found")
            return
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except json.JSONDecodeError as error:
            self.fail(f"Scoop manifest is not valid JSON: {error}")
            return
        required = ["version", "description", "homepage", "license", "architecture"]
        for key in required:
            if not data.get(key):
                self.fail(f"Scoop manifest is missing {key}")
        version = data.get("version")
        if not isinstance(version, str):
            self.fail("Scoop manifest version is not a string")
            return
        self.version = version
        arch = data.get("architecture", {}).get("64bit", {})
        raw_url = arch.get("url")
        digest = arch.get("hash")
        if not isinstance(raw_url, str) or not isinstance(digest, str):
            self.fail("Scoop manifest 64bit architecture needs url and hash")
            return
        if not SHA256_RE.match(digest.lower()):
            self.fail("Scoop manifest hash is not a sha256 digest")
            return
        match = ASSET_URL_RE.match(raw_url)
        if match is None:
            self.fail(f"Scoop URL does not name a release asset: {raw_url}")
        else:
            tag_version, asset = match.group(1), match.group(2)
            if tag_version != self.version:
                self.fail(f"Scoop URL names v{tag_version}, manifest is {self.version}")
            self.entries.append((asset, digest))
        auto = data.get("autoupdate", {}).get("architecture", {}).get("64bit", {})
        auto_url = auto.get("url", "")
        if not isinstance(auto_url, str) or "/v$version/" not in auto_url:
            self.fail("Scoop autoupdate URL does not use /v$version/")
        auto_hash = data.get("autoupdate", {}).get("hash", {})
        if not isinstance(auto_hash, dict) or auto_hash.get("url") != "$baseurl/SHA256SUMS.txt":
            self.fail("Scoop autoupdate hash does not use $baseurl/SHA256SUMS.txt")

    def validate(self, release: Release) -> None:
        if self.version != release.version:
            self.fail(f"version {self.version} does not match release {release.tag}")
        errors_before = len(self.errors)
        for asset, digest in self.entries:
            self.check_release_asset(release, asset, digest)
        if self.entries and len(self.errors) == errors_before:
            self.detail = f"{len(self.entries)} Scoop asset(s) match"


def winget_string(value: object) -> bool:
    return isinstance(value, str) and bool(value.strip())


class WingetManifest(Manifest):
    path = "packaging/winget"

    def __init__(self) -> None:
        super().__init__()
        self.docs: dict[str, dict] = {}
        self.entries: list[tuple[str, str]] = []
        self.schema_detail = ""

    def parse(self, root: Path) -> None:
        directory = root / self.path
        if yaml is None:
            self.fail("PyYAML is required to validate the winget manifests (python-yaml)")
            return
        if not directory.is_dir():
            self.fail("winget manifest directory not found")
            return
        expected = {
            "guangzhuwu.Verilume.yaml": ("version", "version"),
            "guangzhuwu.Verilume.installer.yaml": ("installer", "installer"),
            "guangzhuwu.Verilume.locale.en-US.yaml": ("defaultLocale", "locale"),
        }
        found = {path.name for path in directory.glob("*.yaml")}
        if found != set(expected):
            self.fail(
                f"winget manifest files are {sorted(found)}, expected {sorted(expected)}"
            )
        manifest_versions = set()
        package_versions = set()
        for name in sorted(expected):
            path = directory / name
            if not path.is_file():
                continue
            try:
                data = yaml.safe_load(path.read_text(encoding="utf-8"))
            except yaml.YAMLError as error:
                self.fail(f"{name} is not valid YAML: {error}")
                continue
            if not isinstance(data, dict):
                self.fail(f"{name} is not a YAML mapping")
                continue
            self.docs[name] = data
            manifest_type, _kind = expected[name]
            self.check_document(name, data, manifest_type)
            if isinstance(data.get("PackageVersion"), str):
                package_versions.add(data["PackageVersion"])
            if isinstance(data.get("ManifestVersion"), str):
                manifest_versions.add(data["ManifestVersion"])
        if len(package_versions) == 1:
            self.version = next(iter(package_versions))
        elif package_versions:
            self.fail(f"winget manifests disagree on PackageVersion: {sorted(package_versions)}")
        if len(manifest_versions) > 1:
            self.fail(f"winget manifests disagree on ManifestVersion: {sorted(manifest_versions)}")
        if self.docs:
            self.entries = self.parse_installer(self.docs)

    def check_document(self, name: str, data: dict, manifest_type: str) -> None:
        required = {
            "version": [
                "PackageIdentifier",
                "PackageVersion",
                "DefaultLocale",
                "ManifestType",
                "ManifestVersion",
            ],
            "installer": [
                "PackageIdentifier",
                "PackageVersion",
                "Installers",
                "ManifestType",
                "ManifestVersion",
            ],
            "defaultLocale": [
                "PackageIdentifier",
                "PackageVersion",
                "PackageLocale",
                "Publisher",
                "PackageName",
                "License",
                "ShortDescription",
                "ManifestType",
                "ManifestVersion",
            ],
        }[manifest_type]
        for key in required:
            if key not in data:
                self.fail(f"{name} is missing required schema field {key}")
        if data.get("ManifestType") != manifest_type:
            self.fail(f"{name} ManifestType must be {manifest_type}")
        identifier = data.get("PackageIdentifier")
        if not isinstance(identifier, str) or not PACKAGE_ID_RE.match(identifier):
            self.fail(f"{name} has an invalid PackageIdentifier")
        if not winget_string(data.get("PackageVersion")):
            self.fail(f"{name} has an invalid PackageVersion")
        manifest_version = data.get("ManifestVersion")
        if not isinstance(manifest_version, str) or not MANIFEST_VERSION_RE.match(
            manifest_version
        ):
            self.fail(f"{name} has an invalid ManifestVersion")
        self.check_common_types(name, data)
        if manifest_type == "version":
            locale = data.get("DefaultLocale")
            if not isinstance(locale, str) or not LOCALE_RE.match(locale):
                self.fail(f"{name} has an invalid DefaultLocale")
        elif manifest_type == "installer":
            installers = data.get("Installers")
            if not isinstance(installers, list) or not installers:
                self.fail(f"{name} Installers must be a non-empty list")
            else:
                for index, entry in enumerate(installers):
                    self.check_installer(name, index, entry)
        elif manifest_type == "defaultLocale":
            locale = data.get("PackageLocale")
            if not isinstance(locale, str) or not LOCALE_RE.match(locale):
                self.fail(f"{name} has an invalid PackageLocale")
            for key in ["Publisher", "PackageName", "License", "ShortDescription"]:
                if not winget_string(data.get(key)):
                    self.fail(f"{name} schema field {key} must be a non-empty string")
            for key in ["PublisherUrl", "PublisherSupportUrl", "PackageUrl", "LicenseUrl"]:
                if key in data and not (isinstance(data[key], str) and URL_RE.match(data[key])):
                    self.fail(f"{name} schema field {key} must be a URL")
            tags = data.get("Tags")
            if tags is not None and (
                not isinstance(tags, list)
                or not all(isinstance(tag, str) and tag for tag in tags)
            ):
                self.fail(f"{name} Tags must be a list of strings")

    def check_common_types(self, name: str, data: dict) -> None:
        types = {
            "InstallerLocale": "locale",
            "InstallerType": "installer_type",
            "Scope": "scope",
            "InstallModes": "install_modes",
        }
        for key, kind in types.items():
            if key not in data:
                continue
            value = data[key]
            if kind == "locale":
                if not isinstance(value, str) or not LOCALE_RE.match(value):
                    self.fail(f"{name} {key} is not a locale")
            elif kind == "installer_type":
                if value not in {
                    "msix", "msi", "appx", "exe", "zip", "inno", "nullsoft", "wix",
                    "burn", "pwa", "portable", "font", None,
                }:
                    self.fail(f"{name} {key} is not a winget InstallerType")
            elif kind == "scope":
                if value not in {"user", "machine", None}:
                    self.fail(f"{name} {key} is not user or machine")
            elif kind == "install_modes":
                self.check_install_modes(name, key, value)

    def check_install_modes(self, name: str, key: str, value: object) -> None:
        allowed = {"interactive", "silent", "silentWithProgress"}
        if value is None:
            return
        if not isinstance(value, list) or not all(item in allowed for item in value):
            self.fail(f"{name} {key} has an unsupported InstallModes value")

    def check_installer(self, name: str, index: int, entry: object) -> None:
        label = f"{name} Installers[{index}]"
        if not isinstance(entry, dict):
            self.fail(f"{label} is not a mapping")
            return
        for key in ["Architecture", "InstallerUrl", "InstallerSha256"]:
            if key not in entry:
                self.fail(f"{label} is missing required schema field {key}")
        if entry.get("Architecture") not in {"x86", "x64", "arm", "arm64", "neutral"}:
            self.fail(f"{label} Architecture is not a winget Architecture")
        url = entry.get("InstallerUrl")
        if not isinstance(url, str) or not URL_RE.match(url) or len(url) > 2048:
            self.fail(f"{label} InstallerUrl is not a schema URL")
        digest = entry.get("InstallerSha256")
        if not isinstance(digest, str) or not re.match(r"^[A-Fa-f0-9]{64}$", digest):
            self.fail(f"{label} InstallerSha256 is not 64 hex characters")
        self.check_common_types(label, entry)

    def parse_installer(self, docs: dict[str, dict]) -> list[tuple[str, str]]:
        entries: list[tuple[str, str]] = []
        installer = docs.get("guangzhuwu.Verilume.installer.yaml", {})
        for index, entry in enumerate(installer.get("Installers", []) or []):
            if not isinstance(entry, dict):
                continue
            url = entry.get("InstallerUrl")
            digest = entry.get("InstallerSha256")
            if not isinstance(url, str) or not isinstance(digest, str):
                continue
            match = ASSET_URL_RE.match(url)
            if match is None:
                self.fail(f"installer URL does not name a release asset: {url}")
                continue
            tag_version, asset = match.group(1), match.group(2)
            if tag_version != self.version:
                self.fail(f"installer URL names v{tag_version}, manifest is {self.version}")
            entries.append((asset, digest))
        return entries

    def validate(self, release: Release) -> None:
        if self.version != release.version:
            self.fail(f"version {self.version} does not match release {release.tag}")
        errors_before = len(self.errors)
        for asset, digest in self.entries:
            self.check_release_asset(release, asset, digest)
        if self.docs:
            manifest_version = self.docs.get(
                "guangzhuwu.Verilume.yaml", {}
            ).get("ManifestVersion", "?")
            self.schema_detail = (
                f"winget schema {manifest_version} valid for {len(self.docs)} file(s)"
            )
            self.detail = self.schema_detail
            if self.entries and len(self.errors) == errors_before:
                self.detail += f"; {len(self.entries)} installer asset(s) match"


def manifests(root: Path) -> list[Manifest]:
    return [
        AurManifest(),
        FormulaManifest(),
        CaskManifest(),
        ScoopManifest(),
        WingetManifest(),
    ]


def parse_manifests(root: Path) -> list[Manifest]:
    checks = manifests(root)
    for check in checks:
        try:
            check.parse(root)
        except Exception as error:  # noqa: BLE001 - report every manifest failure
            check.fail(f"parse error: {error}")
    return checks


def validate_manifests(checks: list[Manifest], release: Release) -> list[Manifest]:
    for check in checks:
        if not check.version:
            continue
        try:
            check.validate(release)
        except Exception as error:  # noqa: BLE001
            check.fail(f"validation error: {error}")
        if not check.detail and not check.errors:
            check.detail = "release assets match"
    return checks


def check_manifests(
    root: Path,
    tag: str | None = None,
    release_json: Path | None = None,
    sums_path: Path | None = None,
) -> int:
    checks = parse_manifests(root)

    versions = {check.version for check in checks if check.version}
    target_tag = tag
    if target_tag is None:
        if not versions:
            for check in checks:
                check.fail("no version could be read from the manifest")
            print_report(checks, None)
            return 1
        if len(versions) > 1:
            summary = ", ".join(f"{check.path}={check.version}" for check in checks)
            for check in checks:
                check.fail(f"manifests disagree on the release version ({summary})")
            print_report(checks, None)
            return 1
        target_tag = f"v{next(iter(versions))}"
    elif not target_tag.startswith("v"):
        target_tag = f"v{target_tag}"

    record = None
    try:
        record = load_release(target_tag, release_json, sums_path)
    except Exception as error:  # noqa: BLE001 - network and fixture errors are reported
        top_error = f"{target_tag}: {error}"
    else:
        top_error = record.error
    if record is None:
        record = Release(
            tag=target_tag,
            version=target_tag[1:] if target_tag.startswith("v") else target_tag,
            error=top_error or "release could not be loaded",
        )
    validate_manifests(checks, record)
    print_report(checks, record)
    return 0 if all(not check.errors for check in checks) and not top_error else 1


def print_report(checks: list[Manifest], release: Release | None) -> None:
    if release is not None:
        print(f"release: {release.tag} ({len(release.names)} release asset(s))")
        if release.error:
            print(f"release error: {release.error}")
    failed = False
    for check in checks:
        status = "OK" if not check.errors else "FAIL"
        version = check.version or "unknown"
        line = f"[{status}] {check.path}: version {version}"
        if check.detail:
            line += f" — {check.detail}"
        print(line)
        for error in check.errors:
            print(f"  {error}")
        failed = failed or bool(check.errors)
    if failed:
        print("manifest validation failed", file=sys.stderr)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=ROOT, help="repository root to check")
    parser.add_argument(
        "--tag", help="validate against this release tag instead of manifest version"
    )
    parser.add_argument("--release-json", type=Path, help="use a local release JSON fixture")
    parser.add_argument("--sums", type=Path, help="use a local SHA256SUMS.txt fixture")
    args = parser.parse_args(argv)
    return check_manifests(args.root, args.tag, args.release_json, args.sums)


if __name__ == "__main__":
    raise SystemExit(main())
