//! Updates from the project's GitHub releases: finding newer versions and their release notes,
//! downloading a release file (size and SHA-256 checked) and installing it. A portable copy
//! swaps its executable in place; a copy installed with the Windows setup program runs the new
//! installer once Verilume has exited. Everything here blocks, so it runs on worker threads.

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use base64::Engine as _;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::jobs::{CancelToken, Progress};

/// GitHub API listing of the releases, newest first.
const RELEASES_API: &str = "https://api.github.com/repos/guangzhuwu/Verilume/releases?per_page=30";
pub const RELEASES_PAGE: &str = "https://github.com/guangzhuwu/Verilume/releases/latest";

const EXE_NAME: &str = if cfg!(windows) {
    "verilume.exe"
} else {
    "verilume"
};
const INSTALLER_ASSET: &str = "verilume-setup-windows-x64.exe";
/// The release archive with this platform's build (names as CI publishes them).
const ARCHIVE_ASSET: Option<&str> = if cfg!(all(windows, target_arch = "x86_64")) {
    Some("verilume-windows-x64.zip")
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("verilume-linux-x64.tar.gz")
} else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    Some("verilume-macos-arm64.tar.gz")
} else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
    Some("verilume-macos-x64.tar.gz")
} else {
    None
};

/// A release version (major.minor.patch with an optional pre-release suffix such as `beta.2`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pre: Option<String>,
}

impl Version {
    pub const fn new(major: u64, minor: u64, patch: u64) -> Version {
        Version {
            major,
            minor,
            patch,
            pre: None,
        }
    }

    /// This build's version, including a candidate suffix when `CARGO_PKG_VERSION` carries one.
    pub fn current() -> Version {
        Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version::new(0, 0, 0))
    }

    /// Parses `1.2.3`, `v1.2.3` or `1.2.3-rc.1`; `1.2` means `1.2.0`.
    pub fn parse(s: &str) -> Option<Version> {
        let s = s.trim();
        let s = s.strip_prefix(['v', 'V']).unwrap_or(s);
        if s.is_empty() {
            return None;
        }
        let (core, pre) = match s.split_once('-') {
            Some((core, pre)) => {
                if !valid_prerelease(pre) {
                    return None;
                }
                (core, Some(pre.to_string()))
            }
            None => (s, None),
        };
        let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
        let version = Version {
            major: parts.next()??,
            minor: parts.next().unwrap_or(Some(0))?,
            patch: parts.next().unwrap_or(Some(0))?,
            pre,
        };
        parts.next().is_none().then_some(version)
    }

    pub fn is_prerelease(&self) -> bool {
        self.pre.is_some()
    }

    fn pre_key(&self) -> Option<&str> {
        self.pre.as_deref()
    }
}

fn valid_prerelease(pre: &str) -> bool {
    !pre.is_empty()
        && pre
            .split('.')
            .all(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
}

fn compare_prerelease(a: Option<&str>, b: Option<&str>) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(a), Some(b)) => {
            let mut left = a.split('.');
            let mut right = b.split('.');
            loop {
                match (left.next(), right.next()) {
                    (None, None) => return Ordering::Equal,
                    (None, Some(_)) => return Ordering::Less,
                    (Some(_), None) => return Ordering::Greater,
                    (Some(x), Some(y)) => {
                        let order = match (numeric_id(x), numeric_id(y)) {
                            (Some(nx), Some(ny)) => nx.cmp(&ny),
                            (Some(_), None) => Ordering::Less,
                            (None, Some(_)) => Ordering::Greater,
                            (None, None) => x.cmp(y),
                        };
                        if order != Ordering::Equal {
                            return order;
                        }
                    }
                }
            }
        }
    }
}

fn numeric_id(id: &str) -> Option<u64> {
    id.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| id.parse().ok())
        .flatten()
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| compare_prerelease(self.pre_key(), other.pre_key()))
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some(pre) = &self.pre {
            write!(f, "-{pre}")?;
        }
        Ok(())
    }
}

/// Which releases an installation is offered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Channel {
    /// Released versions only; a candidate is never offered.
    #[default]
    Stable,
    /// Released versions and pre-release candidates.
    Candidate,
}

impl Channel {
    pub fn parse(s: &str) -> Option<Channel> {
        match s.trim().to_ascii_lowercase().as_str() {
            "stable" => Some(Channel::Stable),
            "candidate" => Some(Channel::Candidate),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Channel::Stable => "stable",
            Channel::Candidate => "candidate",
        }
    }

    fn admits(self, github_prerelease: bool, version: &Version) -> bool {
        match self {
            Channel::Stable => !github_prerelease && !version.is_prerelease(),
            Channel::Candidate => true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Release {
    pub version: Version,
    /// Release notes (Markdown).
    pub notes: String,
    /// The release page on GitHub.
    pub page: String,
    pub assets: Vec<Asset>,
}

impl Release {
    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// Lowercase hex SHA-256 that GitHub computed on upload, when known.
    pub sha256: Option<String>,
    /// The detached Ed25519 signature asset (`<name>.sig`) published with the release.
    pub signature: Option<SignatureAsset>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SignatureAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: Option<String>,
}

/// A release-signing public key with the dates during which it is accepted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseKey {
    pub id: String,
    pub accepted_from: String,
    pub retired_from: Option<String>,
    pub public: Vec<u8>,
}

/// Parses keyring lines of the form `<id> <accepted-from> <retired-from|-> <base64 public key>`.
pub fn parse_keyring(text: &str) -> Result<Vec<ReleaseKey>, String> {
    let mut keys = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() != 4 {
            return Err(format!("Keyring line {} needs 4 fields.", n + 1));
        }
        if !valid_date(fields[1]) || (fields[2] != "-" && !valid_date(fields[2])) {
            return Err(format!("Keyring line {} has an invalid date.", n + 1));
        }
        if keys.iter().any(|k: &ReleaseKey| k.id == fields[0]) {
            return Err(format!(
                "Keyring line {} repeats key id {}.",
                n + 1,
                fields[0]
            ));
        }
        let public = base64::engine::general_purpose::STANDARD
            .decode(fields[3])
            .map_err(|_| format!("Keyring line {} has an invalid public key.", n + 1))?;
        if public.len() != ring::signature::ED25519_PUBLIC_KEY_LEN {
            return Err(format!(
                "Keyring line {} is not a 32-byte Ed25519 key.",
                n + 1
            ));
        }
        keys.push(ReleaseKey {
            id: fields[0].to_string(),
            accepted_from: fields[1].to_string(),
            retired_from: (fields[2] != "-").then(|| fields[2].to_string()),
            public,
        });
    }
    if keys.is_empty() {
        return Err("The release keyring is empty.".into());
    }
    Ok(keys)
}

fn valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    if !b
        .iter()
        .enumerate()
        .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
    {
        return false;
    }
    let month = s[5..7].parse::<u32>().unwrap_or(0);
    let day = s[8..10].parse::<u32>().unwrap_or(0);
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

/// Verifies a base64 Ed25519 signature over `payload` with a key active on `on_date`
/// (`YYYY-MM-DD`, UTC), returning the id of the key that verified it.
pub fn verify_signature(
    keys: &[ReleaseKey],
    payload: &[u8],
    signature_b64: &str,
    on_date: &str,
) -> Result<String, String> {
    let clean: String = signature_b64
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    let signature = base64::engine::general_purpose::STANDARD
        .decode(clean)
        .map_err(|_| "The update signature is not valid base64.".to_string())?;
    if signature.len() != 64 {
        return Err("The update signature has the wrong length.".into());
    }
    let mut active = 0usize;
    for key in keys {
        let accepted = key.accepted_from.as_str() <= on_date;
        let retired = key.retired_from.as_deref().is_some_and(|r| on_date >= r);
        if !accepted || retired {
            continue;
        }
        active += 1;
        let verifier = ring::signature::UnparsedPublicKey::new(
            &ring::signature::ED25519,
            key.public.as_slice(),
        );
        if verifier.verify(payload, &signature).is_ok() {
            return Ok(key.id.clone());
        }
    }
    if active == 0 {
        return Err(format!(
            "The update signature cannot be checked: no release signing key is active on {on_date}."
        ));
    }
    Err("The update signature does not match any active release signing key.".into())
}

/// The committed release keyring compiled into the running build.
pub fn bundled_keyring() -> Result<Vec<ReleaseKey>, String> {
    parse_keyring(include_str!("../packaging/release-keyring.txt"))
}

/// Today's UTC date as `YYYY-MM-DD`.
pub fn today_utc() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    utc_date_from_unix_days((secs / 86_400) as i64)
}

fn utc_date_from_unix_days(z: i64) -> String {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

/// The stable releases newer than `current` in a GitHub "list releases" answer, newest first.
pub fn parse_newer(json: &str, current: Version) -> Result<Vec<Release>, String> {
    parse_newer_in(json, current, Channel::Stable)
}

/// The releases newer than `current` admitted by `channel`, newest first.
pub fn parse_newer_in(
    json: &str,
    current: Version,
    channel: Channel,
) -> Result<Vec<Release>, String> {
    let list: Vec<ApiRelease> =
        serde_json::from_str(json).map_err(|e| format!("Unexpected answer from GitHub: {e}"))?;
    let mut out: Vec<Release> = list
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let version = Version::parse(&r.tag_name)?;
            if !channel.admits(r.prerelease, &version) || version <= current {
                return None;
            }
            let all: Vec<Asset> = r
                .assets
                .into_iter()
                .map(|a| Asset {
                    sha256: a
                        .digest
                        .and_then(|d| d.strip_prefix("sha256:").map(|h| h.to_ascii_lowercase())),
                    name: a.name,
                    url: a.browser_download_url,
                    size: a.size,
                    signature: None,
                })
                .collect();
            let signatures: Vec<SignatureAsset> = all
                .iter()
                .filter(|a| a.name.ends_with(".sig"))
                .map(|a| SignatureAsset {
                    name: a.name.clone(),
                    url: a.url.clone(),
                    size: a.size,
                    sha256: a.sha256.clone(),
                })
                .collect();
            let assets = all
                .into_iter()
                .map(|mut a| {
                    let sig_name = format!("{}.sig", a.name);
                    a.signature = signatures.iter().find(|s| s.name == sig_name).cloned();
                    a
                })
                .collect();
            Some(Release {
                version,
                notes: r.body.unwrap_or_default(),
                page: r.html_url,
                assets,
            })
        })
        .collect();
    out.sort_by(|a, b| b.version.cmp(&a.version));
    out.dedup_by(|a, b| a.version == b.version);
    Ok(out)
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(format!(
            "Verilume/{} (+https://github.com/guangzhuwu/Verilume)",
            env!("CARGO_PKG_VERSION")
        ))
        .timeout_connect(Some(Duration::from_secs(15)))
        // A stalled connection fails instead of hanging; a slow download that moves is fine.
        .timeout_per_read(Some(Duration::from_secs(30)))
        .proxy(crate::net_proxy::proxy())
        .build()
        .new_agent()
}

fn net_error(e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(403 | 429) => {
            "GitHub refused the request (rate limit). Try again later.".into()
        }
        ureq::Error::StatusCode(code) => format!("GitHub answered with HTTP status {code}."),
        e => format!("Could not reach GitHub: {e}"),
    }
}

/// Asks GitHub for the releases newer than `current` admitted by `channel`, newest first.
pub fn check_channel(current: Version, channel: Channel) -> Result<Vec<Release>, String> {
    let mut resp = agent()
        .get(RELEASES_API)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .map_err(net_error)?;
    let json = resp.body_mut().read_to_string().map_err(net_error)?;
    parse_newer_in(&json, current, channel)
}

/// Asks GitHub for the stable releases newer than `current`, newest first.
pub fn check(current: Version) -> Result<Vec<Release>, String> {
    check_channel(current, Channel::Stable)
}

/// How this copy of Verilume updates itself.
#[derive(Clone, Debug, PartialEq)]
pub enum Method {
    /// Unpack the release archive and swap the executable `exe` for the new one (or, for an
    /// AppImage, swap the AppImage file `exe` for the new AppImage).
    Replace { asset: Asset, exe: PathBuf },
    /// Installed with the Windows setup program: run the new installer after Verilume exits, so
    /// the version in "Installed apps", the shortcuts and the uninstaller stay right.
    Installer { asset: Asset },
    /// Installed by a package manager (or cargo): the user runs its update command, so the
    /// manager keeps knowing which version is installed (and `/usr/bin` needs root anyway).
    Package(Manager),
    /// The release has no build for this platform.
    Manual,
}

/// What installed this copy, when it was not the Windows setup program or a download.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manager {
    Cargo,
    Scoop,
    Homebrew,
    /// The `verilume-app` cask (Verilume.app).
    HomebrewCask,
    /// The `verilume-bin` package from the AUR.
    Aur,
    /// The `.deb` package from the release.
    Deb,
    /// The `.rpm` package from the release, installed with dnf (Fedora, RHEL and its rebuilds).
    Rpm,
    /// The `.rpm` package from the release on openSUSE, which installs it with zypper.
    RpmZypper,
}

impl Manager {
    /// The name in "This copy was installed with {manager}."
    pub fn name(self) -> &'static str {
        match self {
            Manager::Cargo => "cargo",
            Manager::Scoop => "Scoop",
            Manager::Homebrew | Manager::HomebrewCask => "Homebrew",
            Manager::Aur => "the AUR",
            Manager::Deb => "the .deb package",
            Manager::Rpm | Manager::RpmZypper => "the .rpm package",
        }
    }

    /// The command that updates it.
    pub fn command(self) -> &'static str {
        match self {
            Manager::Cargo => "cargo install verilume",
            Manager::Scoop => "scoop update verilume",
            Manager::Homebrew => "brew upgrade verilume",
            Manager::HomebrewCask => "brew upgrade --cask verilume-app",
            Manager::Aur => "yay -S verilume-bin",
            Manager::Deb => "sudo apt install ./verilume-linux-x64.deb",
            Manager::Rpm => "sudo dnf install ./verilume-linux-x64.rpm",
            Manager::RpmZypper => {
                "sudo zypper install --allow-unsigned-rpm ./verilume-linux-x64.rpm"
            }
        }
    }
}

/// The release's AppImage, which an AppImage updates to.
const APPIMAGE_ASSET: &str = "verilume-linux-x64.AppImage";

/// Path of the running executable; on Unix with symlinks resolved, so the real file is replaced.
/// Run from an AppImage, the AppImage file: the executable inside it is on a read-only mount.
pub fn current_exe() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let exe = if cfg!(windows) {
        exe
    } else {
        fs::canonicalize(&exe).unwrap_or(exe)
    };
    Ok(appimage_of(
        &exe,
        std::env::var_os("APPDIR"),
        std::env::var_os("APPIMAGE"),
    )
    .unwrap_or(exe))
}

/// The AppImage file `exe` runs from. Its runtime sets APPDIR (the mount) and APPIMAGE (the
/// file); a program started from another AppImage inherits both, so `exe` must be inside APPDIR.
fn appimage_of(
    exe: &Path,
    appdir: Option<std::ffi::OsString>,
    appimage: Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    let (dir, file) = (PathBuf::from(appdir?), PathBuf::from(appimage?));
    let dir = fs::canonicalize(&dir).unwrap_or(dir);
    (exe.starts_with(&dir) && !dir.as_os_str().is_empty()).then_some(file)
}

/// How this copy would install an update, named for a diagnostics copy without
/// touching the network.
pub fn local_backend() -> &'static str {
    let assets = [ARCHIVE_ASSET, Some(INSTALLER_ASSET), Some(APPIMAGE_ASSET)]
        .into_iter()
        .flatten()
        .map(|name| Asset {
            name: name.to_string(),
            url: String::new(),
            size: 0,
            sha256: None,
            signature: None,
        })
        .collect();
    let release = Release {
        version: Version::current(),
        notes: String::new(),
        page: String::new(),
        assets,
    };
    let exe = current_exe().unwrap_or_default();
    backend_name(&method(&release, &exe))
}

/// The stable name of one update method for the diagnostics copy.
fn backend_name(method: &Method) -> &'static str {
    match method {
        Method::Replace { asset, .. } if asset.name == APPIMAGE_ASSET => "AppImage replacement",
        Method::Replace { .. } => "archive replacement",
        Method::Installer { .. } => "Windows installer",
        Method::Package(Manager::Cargo) => "package (cargo)",
        Method::Package(Manager::Scoop) => "package (Scoop)",
        Method::Package(Manager::Homebrew) => "package (Homebrew)",
        Method::Package(Manager::HomebrewCask) => "package (Homebrew cask)",
        Method::Package(Manager::Aur) => "package (AUR)",
        Method::Package(Manager::Deb) => "package (.deb)",
        Method::Package(Manager::Rpm | Manager::RpmZypper) => "package (.rpm)",
        Method::Manual => "manual download",
    }
}

/// Picks the update method for the executable at `exe` (reads the file system).
pub fn method(release: &Release, exe: &Path) -> Method {
    let appimage = std::env::current_exe().is_ok_and(|e| {
        fs::canonicalize(&e).is_ok_and(|e| {
            appimage_of(&e, std::env::var_os("APPDIR"), std::env::var_os("APPIMAGE")).is_some()
        })
    });
    method_in(release, exe, appimage, Path::new("/"))
}

/// [`method`], with the system's folders under `root` (for the tests).
fn method_in(release: &Release, exe: &Path, appimage: bool, root: &Path) -> Method {
    let dir = exe.parent().unwrap_or(Path::new(""));
    // Inno Setup puts its uninstaller next to the installed program.
    if cfg!(windows) && dir.join("unins000.exe").is_file() {
        return release
            .asset(INSTALLER_ASSET)
            .map_or(Method::Manual, |a| Method::Installer { asset: a.clone() });
    }
    let name = if appimage {
        Some(APPIMAGE_ASSET)
    } else if let Some(m) = package_manager(exe, root) {
        return Method::Package(m);
    } else {
        ARCHIVE_ASSET
    };
    match name.and_then(|name| release.asset(name)) {
        Some(a) => Method::Replace {
            asset: a.clone(),
            exe: exe.to_path_buf(),
        },
        None => Method::Manual,
    }
}

/// What installed the executable `exe`, judged by where it is and what the managers keep
/// beside it; the system's folders are under `root`.
fn package_manager(exe: &Path, root: &Path) -> Option<Manager> {
    let dir = exe.parent()?;
    if is_cargo_bin(dir) {
        return Some(Manager::Cargo);
    }
    // Scoop keeps the manifest and its install record in each version's folder.
    if dir.join("manifest.json").is_file() && dir.join("install.json").is_file() {
        return Some(Manager::Scoop);
    }
    let parts: Vec<&std::ffi::OsStr> = exe.iter().collect();
    if parts
        .windows(2)
        .any(|w| w[0] == "Cellar" && w[1] == "verilume")
    {
        return Some(Manager::Homebrew);
    }
    // The cask moves Verilume.app to Applications and keeps its record in the Caskroom.
    let in_app = parts
        .windows(3)
        .any(|w| w[0].to_string_lossy().ends_with(".app") && w[1] == "Contents" && w[2] == "MacOS");
    if in_app
        && [
            "opt/homebrew/Caskroom/verilume-app",
            "usr/local/Caskroom/verilume-app",
        ]
        .iter()
        .any(|p| root.join(p).is_dir())
    {
        return Some(Manager::HomebrewCask);
    }
    if dir == root.join("usr").join("bin") {
        let pacman = fs::read_dir(root.join("var/lib/pacman/local")).is_ok_and(|mut d| {
            d.any(|e| e.is_ok_and(|e| e.file_name().to_string_lossy().starts_with("verilume-bin-")))
        });
        if pacman {
            return Some(Manager::Aur);
        }
        if root.join("var/lib/dpkg/info/verilume.list").is_file() {
            return Some(Manager::Deb);
        }
        // The .rpm puts the license where rpm-based systems keep them (the .deb does not), on a
        // system with an rpm database.
        let rpmdb = ["usr/lib/sysimage/rpm", "var/lib/rpm"]
            .iter()
            .any(|d| root.join(d).is_dir());
        if rpmdb && root.join("usr/share/licenses/verilume/LICENSE").is_file() {
            // openSUSE has zypper instead of dnf. The package is not signed, so zypper has to
            // be told that it may install it.
            if root.join("usr/bin/zypper").is_file() {
                return Some(Manager::RpmZypper);
            }
            return Some(Manager::Rpm);
        }
    }
    None
}

fn is_cargo_bin(dir: &Path) -> bool {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(|h| PathBuf::from(h).join(".cargo"));
    let cargo_home = std::env::var_os("CARGO_HOME").map(PathBuf::from).or(home);
    match (
        cargo_home.and_then(|h| fs::canonicalize(h.join("bin")).ok()),
        fs::canonicalize(dir),
    ) {
        (Some(bin), Ok(dir)) => bin == dir,
        _ => false,
    }
}

/// `path` with `suffix` appended to its file name (`verilume.exe` → `verilume.exe.old`).
fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// Where the Windows installer is downloaded to.
pub fn download_dir() -> PathBuf {
    std::env::temp_dir().join("verilume-update")
}

/// Downloads `asset` to `dest` and checks its size, SHA-256 and Ed25519 release signature; on any
/// failure, or when `cancel` fires, nothing is left at `dest`.
pub fn download(
    asset: &Asset,
    dest: &Path,
    progress: &Progress,
    cancel: &CancelToken,
) -> Result<(), String> {
    let keys = bundled_keyring()?;
    download_verified(asset, dest, progress, cancel, &keys, &today_utc()).map(|_| ())
}

fn fetch_signature(signature: &SignatureAsset) -> Result<String, String> {
    if signature.url.is_empty() {
        return Err(
            "The download is unauthenticated: the release signature has no address.".into(),
        );
    }
    let resp = agent().get(&signature.url).call().map_err(net_error)?;
    let mut text = String::new();
    resp.into_body()
        .into_reader()
        .take(4097)
        .read_to_string(&mut text)
        .map_err(|e| format!("The update signature download failed: {e}"))?;
    if text.len() > 4096 {
        return Err("The update signature file is too large.".into());
    }
    if signature.size > 0 && text.len() as u64 != signature.size {
        return Err("The update signature file does not match its reported size.".into());
    }
    Ok(text)
}

/// [`download`] against an explicit keyring and date, returning the id of the key that verified
/// the asset. The destination is only written after both digest and signature pass.
pub fn download_verified(
    asset: &Asset,
    dest: &Path,
    progress: &Progress,
    cancel: &CancelToken,
    keys: &[ReleaseKey],
    on_date: &str,
) -> Result<String, String> {
    let part = sibling(dest, ".part");
    let dir = dest.parent().unwrap_or(Path::new("."));
    // Created before the request, so an unwritable folder fails without a download.
    let mut file = fs::create_dir_all(dir)
        .and_then(|()| crate::decompress::create_guarded(&part, 1 << 20))
        .map_err(|e| format!("Verilume cannot write to {}: {e}", dir.display()))?;
    progress.set_total(asset.size);
    progress.set_done(0);
    let result = (|| {
        let resp = agent().get(&asset.url).call().map_err(net_error)?;
        let mut body = resp.into_body().into_reader();
        let mut hash = Sha256::new();
        let mut buf = vec![0u8; 256 * 1024];
        let mut got = 0u64;
        loop {
            if cancel.is_cancelled() {
                return Err("Cancelled.".to_string());
            }
            let n = body
                .read(&mut buf)
                .map_err(|e| format!("The download failed: {e}"))?;
            if n == 0 {
                break;
            }
            got += n as u64;
            if got > asset.size {
                return Err("The download is larger than GitHub reported.".into());
            }
            hash.update(&buf[..n]);
            file.write_all(&buf[..n])
                .map_err(|e| format!("{}: {e}", part.display()))?;
            progress.set_done(got);
        }
        if got != asset.size {
            return Err(format!(
                "The download stopped early ({got} of {} bytes).",
                asset.size
            ));
        }
        if let Some(want) = &asset.sha256 {
            if hex(&hash.finalize()) != *want {
                return Err(
                    "The downloaded file is damaged (its SHA-256 does not match the release)."
                        .into(),
                );
            }
        }
        // What the guard still holds has not reached the file, so it goes down before the sync.
        file.flush()
            .and_then(|()| file.inner().get_ref().sync_all())
            .map_err(|e| format!("{}: {e}", part.display()))?;
        let signature = asset.signature.as_ref().ok_or_else(|| {
            "The download is unauthenticated: the release has no signature file.".to_string()
        })?;
        let sig_text = fetch_signature(signature)?;
        let staged = File::open(&part).map_err(|e| format!("{}: {e}", part.display()))?;
        let key_id = if asset.size == 0 {
            verify_signature(keys, &[], &sig_text, on_date)?
        } else {
            // The file was synced above and the map is dropped before the rename below.
            let map = unsafe { memmap2::Mmap::map(&staged) }
                .map_err(|e| format!("{}: {e}", part.display()))?;
            verify_signature(keys, &map, &sig_text, on_date)?
        };
        Ok(key_id)
    })();
    drop(file);
    match result.and_then(|key_id| {
        fs::rename(&part, dest)
            .map_err(|e| format!("{}: {e}", dest.display()))
            .map(|()| key_id)
    }) {
        Ok(key_id) => Ok(key_id),
        Err(e) => {
            let _ = fs::remove_file(&part);
            Err(e)
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Downloads the release archive next to `exe`, unpacks the new executable and swaps it in (an
/// AppImage is itself the new file). The running program keeps working; the new version starts
/// next time.
pub fn update_exe(
    asset: &Asset,
    exe: &Path,
    progress: &Progress,
    cancel: &CancelToken,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let app = macos_app_bundle(exe);
    // An app bundle is signed as a whole, so nothing temporary may live inside it while it is
    // re-signed: stage next to the bundle, not beside the executable inside Contents/MacOS.
    #[cfg(target_os = "macos")]
    let stage_base = app.as_deref().unwrap_or(exe);
    #[cfg(not(target_os = "macos"))]
    let stage_base = exe;
    let staged = sibling(stage_base, ".new");
    if asset.name.ends_with(".AppImage") {
        download(asset, &staged, progress, cancel)?;
        let result = install_exe(&staged, exe);
        if result.is_err() {
            let _ = fs::remove_file(&staged);
        }
        return result;
    }
    let archive = sibling(
        stage_base,
        if asset.name.ends_with(".zip") {
            ".update.zip"
        } else {
            ".update.tar.gz"
        },
    );
    download(asset, &archive, progress, cancel)?;
    let result = extract_exe(&archive, &staged).and_then(|()| {
        #[cfg(target_os = "macos")]
        if let Some(app) = &app {
            let _ = fs::remove_file(&archive);
            return install_signed_app_exe(&staged, exe, app);
        }
        install_exe(&staged, exe)
    });
    let _ = fs::remove_file(&archive);
    if result.is_err() {
        let _ = fs::remove_file(&staged);
    }
    result
}

#[cfg(target_os = "macos")]
fn macos_app_bundle(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    (macos.file_name()? == "MacOS").then_some(())?;
    let contents = macos.parent()?;
    (contents.file_name()? == "Contents").then_some(())?;
    let app = contents.parent()?;
    (app.extension()? == "app").then(|| app.to_path_buf())
}

#[cfg(target_os = "macos")]
fn install_signed_app_exe(staged: &Path, exe: &Path, app: &Path) -> Result<(), String> {
    let backup = sibling(app, ".old");
    let _ = fs::remove_file(&backup);
    fs::copy(exe, &backup).map_err(|e| format!("Could not back up {}: {e}", exe.display()))?;
    if let Err(e) = install_exe(staged, exe) {
        let _ = fs::remove_file(&backup);
        return Err(e);
    }
    if let Err(e) = resign_macos_app(app) {
        let _ = fs::rename(&backup, exe);
        let _ = resign_macos_app(app);
        return Err(e);
    }
    let _ = fs::remove_file(&backup);
    Ok(())
}

#[cfg(target_os = "macos")]
fn resign_macos_app(app: &Path) -> Result<(), String> {
    let out = Command::new("/usr/bin/codesign")
        .args(["--force", "--sign", "-", "--timestamp=none"])
        .arg(app)
        .output()
        .map_err(|e| format!("Could not run codesign: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let message = String::from_utf8_lossy(&out.stderr);
    Err(format!(
        "Could not re-sign {} after the update: {}",
        app.display(),
        message.trim()
    ))
}

/// Writes the Verilume executable found in a release archive (`.zip` or `.tar.gz`) to `out`.
pub fn extract_exe(archive: &Path, out: &Path) -> Result<(), String> {
    let bad = |e: &dyn fmt::Display| format!("Could not unpack {}: {e}", archive.display());
    let file = File::open(archive).map_err(|e| bad(&e))?;
    let found = if archive.to_string_lossy().ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(file).map_err(|e| bad(&e))?;
        let mut found = false;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(|e| bad(&e))?;
            if entry.is_file()
                && entry
                    .name()
                    .is_ok_and(|n| n.rsplit(['/', '\\']).next() == Some(EXE_NAME))
            {
                write_file(&mut entry, out)?;
                found = true;
                break;
            }
        }
        found
    } else {
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
        let mut found = false;
        for entry in tar.entries().map_err(|e| bad(&e))? {
            let mut entry = entry.map_err(|e| bad(&e))?;
            if entry.header().entry_type().is_file()
                && entry
                    .path()
                    .is_ok_and(|p| p.file_name().is_some_and(|n| n == EXE_NAME))
            {
                write_file(&mut entry, out)?;
                found = true;
                break;
            }
        }
        found
    };
    if found {
        Ok(())
    } else {
        Err(format!("The release archive does not contain {EXE_NAME}."))
    }
}

fn write_file(r: &mut impl Read, out: &Path) -> Result<(), String> {
    let err = |e: io::Error| format!("{}: {e}", out.display());
    // The program inside the archive is tens of megabytes, and the answer arrives before a person
    // could stop the run.
    let mut f = crate::decompress::create_guarded(out, 1 << 20).map_err(err)?;
    io::copy(r, &mut f).map_err(err)?;
    f.flush()
        .and_then(|()| f.inner().get_ref().sync_all())
        .map_err(err)
}

/// Moves the new executable `staged` to `exe`. Windows cannot overwrite a running executable
/// but can rename it, so the old one is moved aside to `<exe>.old` first (removed by `cleanup`).
fn install_exe(staged: &Path, exe: &Path) -> Result<(), String> {
    let err = |e: io::Error| format!("Could not replace {}: {e}", exe.display());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(exe)
            .map(|m| m.permissions().mode() & 0o777)
            .unwrap_or(0o755);
        fs::set_permissions(staged, fs::Permissions::from_mode(mode)).map_err(err)?;
    }
    if cfg!(windows) {
        let old = sibling(exe, ".old");
        let _ = fs::remove_file(&old);
        fs::rename(exe, &old).map_err(err)?;
        if let Err(e) = fs::rename(staged, exe) {
            let _ = fs::rename(&old, exe);
            return Err(err(e));
        }
        Ok(())
    } else {
        fs::rename(staged, exe).map_err(err)
    }
}

/// Removes what an earlier update left behind: the previous executable (Windows keeps it until
/// that process has exited), half-done downloads and the downloaded installer.
pub fn cleanup(exe: &Path) {
    let leftovers = [
        ".old",
        ".new",
        ".new.part",
        ".update.zip",
        ".update.zip.part",
        ".update.tar.gz",
        ".update.tar.gz.part",
    ];
    for suffix in leftovers {
        let _ = fs::remove_file(sibling(exe, suffix));
    }
    #[cfg(target_os = "macos")]
    if let Some(app) = macos_app_bundle(exe) {
        for suffix in leftovers {
            let _ = fs::remove_file(sibling(&app, suffix));
        }
    }
    if cfg!(windows) {
        let _ = fs::remove_dir_all(download_dir());
    }
}

/// Starts `exe` as a new process (the updated Verilume).
pub fn relaunch(exe: &Path) -> io::Result<()> {
    Command::new(exe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
}

/// Starts the downloaded Windows installer without its wizard pages (it keeps the previous
/// folder, install mode and tasks). With `relaunch` it opens Verilume again when it is done;
/// see the `[Run]` section of installer/verilume.iss.
pub fn run_installer(setup: &Path, relaunch: bool) -> io::Result<()> {
    let mut cmd = Command::new(setup);
    cmd.args([
        "/SILENT",
        "/SUPPRESSMSGBOXES",
        "/NORESTART",
        "/CLOSEAPPLICATIONS",
        "/NORESTARTAPPLICATIONS",
    ]);
    if relaunch {
        cmd.arg("/relaunch=1");
    }
    cmd.spawn().map(drop)
}

// ---------------------------------------------------------------------------------------------
// Release notes: the Markdown subset GitHub release notes use, parsed for the update dialog.

/// The part of a release's notes for the update dialog: its "What's new" section when it has
/// one (the notes also list the downloads and other text that is the same every release),
/// otherwise all of them.
pub fn whats_new(notes: &str) -> &str {
    let mut start: Option<(usize, usize)> = None;
    let mut pos = 0;
    for line in notes.split_inclusive('\n') {
        if let Some((level, title)) = heading(line.trim()) {
            match start {
                None => {
                    let t = title.to_lowercase().replace('’', "'");
                    if t.starts_with("what's new")
                        || t.starts_with("what's changed")
                        || t == "changes"
                        || t == "changelog"
                    {
                        start = Some((pos + line.len(), level));
                    }
                }
                Some((s, l)) if level <= l => return notes[s..pos].trim(),
                Some(_) => {}
            }
        }
        pos += line.len();
    }
    match start {
        Some((s, _)) => notes[s..].trim(),
        None => notes.trim(),
    }
}

fn heading(line: &str) -> Option<(usize, &str)> {
    let level = line.bytes().take_while(|&b| b == b'#').count();
    let title = line[level..].strip_prefix(' ')?;
    (1..=6)
        .contains(&level)
        .then(|| (level, title.trim().trim_end_matches('#').trim()))
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Heading(Vec<Span>),
    /// A list item or table row, with its nesting depth.
    Item(usize, Vec<Span>),
    Paragraph(Vec<Span>),
    Code(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Span {
    Text(String),
    Strong(String),
    /// Words a pair of tildes struck out, which is how notes mark something no longer true.
    Strike(String),
    Code(String),
    /// Label and URL.
    Link(String, String),
}

/// Parses release notes into blocks. Covers what release notes use: headings, lists, tables
/// (one row per item, the header row dropped), code blocks, **bold**, `code`, ~~struck~~ and
/// links; images are left out.
pub fn parse_notes(md: &str) -> Vec<Block> {
    enum Raw {
        Heading(String),
        Item(usize, String),
        Para(String),
        Code(String),
    }
    let mut raw: Vec<Raw> = Vec::new();
    // A fence the notes stand inside of: the marks that opened it, which decide what shuts it, and
    // the lines it holds. A note written without an editor opens its fence with tildes.
    let mut code: Option<(u8, usize, String)> = None;
    // A line right after a list item or paragraph line continues it.
    let mut open = false;
    let mut table_row = false;
    for line in md.lines() {
        if let Some((mark, marks, c)) = &mut code {
            if crate::markdown::fence_shut(*mark, *marks, line) {
                raw.push(Raw::Code(std::mem::take(c)));
                code = None;
            } else {
                c.push_str(line);
                c.push('\n');
            }
            continue;
        }
        let t = line.trim();
        let depth = (line.len() - line.trim_start().len()) / 2;
        let was_table_row = std::mem::replace(&mut table_row, false);
        if t.is_empty() || crate::markdown::rule(t) {
            open = false;
        } else if let Some((mark, marks)) = crate::markdown::fence_open(t) {
            code = Some((mark, marks, String::new()));
            open = false;
        } else if let Some((_, title)) = heading(t) {
            raw.push(Raw::Heading(title.to_string()));
            open = false;
        } else if let Some(rest) = t
            .strip_prefix("- ")
            .or_else(|| t.strip_prefix("* "))
            .or_else(|| t.strip_prefix("+ "))
        {
            raw.push(Raw::Item(depth, rest.trim().to_string()));
            open = true;
        } else if t.split_once(". ").is_some_and(|(n, _)| {
            (1..=3).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit())
        }) {
            // Numbered items keep their number.
            raw.push(Raw::Item(depth, t.to_string()));
            open = true;
        } else if t.starts_with('|') {
            let cells: Vec<&str> = t.trim_matches('|').split('|').map(str::trim).collect();
            if cells
                .iter()
                .all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')))
            {
                // The separator under the header row: the row before it was the header.
                if was_table_row {
                    raw.pop();
                }
            } else {
                raw.push(Raw::Item(0, cells.join(" · ")));
                table_row = true;
            }
            open = false;
        } else {
            let t = t.trim_start_matches('>').trim();
            match raw.last_mut() {
                Some(Raw::Item(_, s) | Raw::Para(s)) if open => {
                    s.push(' ');
                    s.push_str(t);
                }
                _ => raw.push(Raw::Para(t.to_string())),
            }
            open = true;
        }
    }
    if let Some((_, _, c)) = code {
        raw.push(Raw::Code(c));
    }
    raw.into_iter()
        .filter_map(|r| match r {
            Raw::Heading(s) => Some(Block::Heading(inline(&s))),
            Raw::Item(d, s) => Some(Block::Item(d, inline(&s))),
            // A paragraph that was only an image has nothing left.
            Raw::Para(s) => Some(inline(&s))
                .filter(|v| !v.is_empty())
                .map(Block::Paragraph),
            Raw::Code(s) => Some(Block::Code(s)),
        })
        .collect()
}

/// Inline Markdown: `**bold**`, `` `code` ``, `~~struck~~`, `[label](url)`, `<url>`, bare URLs and
/// `www.` addresses and the email addresses written on their own.
fn inline(s: &str) -> Vec<Span> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut strong = false;
    let flush = |text: &mut String, out: &mut Vec<Span>, strong: bool| {
        if !text.is_empty() {
            let t = std::mem::take(text);
            out.push(if strong {
                Span::Strong(t)
            } else {
                Span::Text(t)
            });
        }
    };
    let mut i = 0;
    while i < s.len() {
        let rest = &s[i..];
        let before = s.get(..i).and_then(|b| b.chars().next_back());
        if let Some(c) = rest
            .strip_prefix('\\')
            .and_then(|r| r.chars().next())
            .filter(char::is_ascii_punctuation)
        {
            text.push(c);
            i += 2;
        } else if rest.starts_with("**") {
            flush(&mut text, &mut out, strong);
            strong = !strong;
            i += 2;
        } else if let Some(len) = rest
            .strip_prefix("~~")
            .and_then(|r| r.find("~~"))
            .filter(|len| *len > 0)
        {
            // What the tildes hold is read as it was written and then struck, so the words of a
            // deprecated line lose their stars without losing the line drawn through them. A code
            // span and a link keep what they are, as they do in the rendering of a file.
            flush(&mut text, &mut out, strong);
            for span in inline(&rest[2..2 + len]) {
                out.push(match span {
                    Span::Text(t) | Span::Strong(t) => Span::Strike(t),
                    other => other,
                });
            }
            i += len + 4;
        } else if let Some(end) = rest.strip_prefix('`').and_then(|r| r.find('`')) {
            flush(&mut text, &mut out, strong);
            out.push(Span::Code(rest[1..1 + end].to_string()));
            i += end + 2;
        } else if let Some((label, url, len)) = rest.strip_prefix('!').and_then(link_at) {
            // No picture can be shown here, so the words written for it stand under its address,
            // which is what the release notes' badges were given them for.
            flush(&mut text, &mut out, strong);
            let words = if label.is_empty() {
                url.to_string()
            } else {
                label.replace("**", "").replace('`', "")
            };
            out.push(Span::Link(words, url.to_string()));
            i += 1 + len;
        } else if let Some((label, url, len)) = link_at(rest) {
            flush(&mut text, &mut out, strong);
            out.push(Span::Link(
                label.replace("**", "").replace('`', ""),
                url.to_string(),
            ));
            i += len;
        } else if let Some((shown, url, len)) =
            rest.strip_prefix('<').and_then(crate::markdown::angle_link)
        {
            flush(&mut text, &mut out, strong);
            out.push(Span::Link(shown, url));
            i += len + 2;
        } else if rest.starts_with("https://") || rest.starts_with("http://") {
            let end = rest
                .find(|c: char| c.is_whitespace() || matches!(c, ')' | '>' | '<'))
                .unwrap_or(rest.len());
            let url = rest[..end].trim_end_matches(['.', ',', ';', ':', '!', '?']);
            flush(&mut text, &mut out, strong);
            out.push(Span::Link(url.to_string(), url.to_string()));
            i += url.len();
        } else if let Some(len) =
            crate::markdown::www_at(rest).filter(|_| !before.is_some_and(crate::markdown::in_word))
        {
            flush(&mut text, &mut out, strong);
            let words = &rest[..len];
            let url = format!("https://{words}");
            out.push(Span::Link(words.to_string(), url));
            i += len;
        } else if let Some((mail, len)) = rest
            .strip_prefix("mailto:")
            .and_then(crate::markdown::email_at)
        {
            flush(&mut text, &mut out, strong);
            let url = format!("mailto:{mail}");
            out.push(Span::Link(url.clone(), url));
            i += 7 + len;
        } else if let Some((mail, len)) = crate::markdown::email_at(rest) {
            flush(&mut text, &mut out, strong);
            out.push(Span::Link(mail.to_string(), format!("mailto:{mail}")));
            i += len;
        } else {
            let c = rest.chars().next().unwrap_or(' ');
            text.push(c);
            i += c.len_utf8();
        }
    }
    flush(&mut text, &mut out, strong);
    out
}

/// A `[label](url)` link at the start of `s`: its label, URL and length.
fn link_at(s: &str) -> Option<(&str, &str, usize)> {
    let close = s.strip_prefix('[')?.find(']')? + 1;
    let url_len = s[close..].strip_prefix("](")?.find(')')?;
    let url = s[close + 2..close + 2 + url_len]
        .split_whitespace()
        .next()?;
    Some((&s[1..close], url, close + 2 + url_len + 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_space::with_free;

    /// The program comes out of the archive at the size of the program, which is more than a volume
    /// with nothing left can hold; the run says so with the room, and the half of it it wrote is
    /// named by the path the caller was given.
    #[test]
    fn an_unpacking_the_volume_cannot_hold_names_the_room() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("verilume");
        let big = vec![7u8; 9 << 20];
        let e = with_free(1, || write_file(&mut &big[..], &out)).unwrap_err();
        assert!(e.contains("free after"), "{e}");
        assert!(e.contains("verilume"), "{e}");
    }

    #[test]
    fn versions() {
        assert_eq!(Version::parse("v0.1.2"), Some(Version::new(0, 1, 2)));
        assert_eq!(Version::parse("1.10"), Some(Version::new(1, 10, 0)));
        assert_eq!(Version::parse(" 2 "), Some(Version::new(2, 0, 0)));
        assert_eq!(Version::parse("1.2.3.4"), None);
        assert_eq!(Version::parse("nightly"), None);
        assert_eq!(Version::parse(""), None);
        assert!(Version::new(0, 10, 0) > Version::new(0, 9, 9));
        assert_eq!(Version::new(1, 2, 3).to_string(), "1.2.3");
        assert!(env!("CARGO_PKG_VERSION").starts_with(&Version::current().to_string()));
    }

    #[test]
    fn prerelease_versions_order_below_their_release() {
        let beta2 = Version::parse("1.27.1-beta.2").unwrap();
        let beta10 = Version::parse("1.27.1-beta.10").unwrap();
        let release = Version::parse("1.27.1").unwrap();
        assert_eq!(beta2.to_string(), "1.27.1-beta.2");
        assert!(beta2 < beta10);
        assert!(beta10 < release);
        assert!(release > beta2);
        assert_eq!(
            Version::parse("1.2.3-rc.1")
                .map(|v| v.to_string())
                .as_deref(),
            Some("1.2.3-rc.1")
        );
        assert_eq!(Version::parse("1.2.3-"), None);
        assert_eq!(Version::parse("1.2.3-beta..1"), None);
    }

    const RELEASES_WITH_CANDIDATE: &str = r###"[
        {"tag_name":"v0.3.0-beta.2","html_url":"https://x/b2","prerelease":true,"assets":[]},
        {"tag_name":"v0.3.0-beta.1","html_url":"https://x/b1","prerelease":false,"assets":[]},
        {"tag_name":"v0.2.9","html_url":"https://x/flagged","prerelease":true,"assets":[]},
        {"tag_name":"v0.1.10","html_url":"https://x/0.1.10","assets":[]},
        {"tag_name":"v0.1.2","html_url":"https://x/0.1.2","assets":[]}
    ]"###;

    #[test]
    fn stable_installations_never_see_prereleases() {
        let stable = parse_newer_in(
            RELEASES_WITH_CANDIDATE,
            Version::new(0, 1, 1),
            Channel::Stable,
        )
        .unwrap();
        let versions: Vec<Version> = stable.iter().map(|r| r.version.clone()).collect();
        assert_eq!(
            versions,
            [
                Version::parse("0.1.10").unwrap(),
                Version::parse("0.1.2").unwrap()
            ]
        );
        assert!(versions.iter().all(|v| !v.is_prerelease()));
        let default_channel = parse_newer(RELEASES_WITH_CANDIDATE, Version::new(0, 1, 1)).unwrap();
        assert_eq!(
            default_channel
                .iter()
                .map(|r| r.version.clone())
                .collect::<Vec<_>>(),
            versions
        );
    }

    #[test]
    fn candidate_channel_admits_prereleases_newest_first() {
        let candidate = parse_newer_in(
            RELEASES_WITH_CANDIDATE,
            Version::new(0, 1, 1),
            Channel::Candidate,
        )
        .unwrap();
        let versions: Vec<Version> = candidate.iter().map(|r| r.version.clone()).collect();
        assert_eq!(
            versions,
            [
                Version::parse("0.3.0-beta.2").unwrap(),
                Version::parse("0.3.0-beta.1").unwrap(),
                Version::parse("0.2.9").unwrap(),
                Version::parse("0.1.10").unwrap(),
                Version::parse("0.1.2").unwrap(),
            ]
        );
    }

    const RELEASES: &str = r###"[
        {"tag_name":"v0.3.0-rc.1","html_url":"https://x/rc","prerelease":true,"assets":[]},
        {"tag_name":"v0.2.1","html_url":"https://x/0.2.1","draft":true,"assets":[]},
        {"tag_name":"v0.1.10","html_url":"https://x/0.1.10","body":"## What's new in 0.1.10\n- B","assets":[
            {"name":"verilume-windows-x64.zip","browser_download_url":"https://x/a.zip",
             "size":10,"digest":"sha256:ABCD"},
            {"name":"verilume-setup-windows-x64.exe","browser_download_url":"https://x/s.exe",
             "size":20,"digest":null}]},
        {"tag_name":"v0.1.2","html_url":"https://x/0.1.2","body":null,"assets":[]},
        {"tag_name":"v0.1.1","html_url":"https://x/0.1.1","body":"old","assets":[]},
        {"tag_name":"latest","html_url":"https://x/latest","assets":[]}
    ]"###;

    #[test]
    fn newer_releases() {
        let r = parse_newer(RELEASES, Version::new(0, 1, 1)).unwrap();
        let v: Vec<Version> = r.iter().map(|r| r.version.clone()).collect();
        assert_eq!(v, [Version::new(0, 1, 10), Version::new(0, 1, 2)]);
        assert_eq!(r[0].notes, "## What's new in 0.1.10\n- B");
        assert_eq!(r[1].notes, "");
        let zip = r[0].asset("verilume-windows-x64.zip").unwrap();
        assert_eq!(
            (zip.url.as_str(), zip.size, zip.sha256.as_deref()),
            ("https://x/a.zip", 10, Some("abcd"))
        );
        assert_eq!(
            r[0].asset("verilume-setup-windows-x64.exe").unwrap().sha256,
            None
        );
        assert!(parse_newer(RELEASES, Version::new(0, 1, 10))
            .unwrap()
            .is_empty());
        assert!(parse_newer("{\"message\":\"Not Found\"}", Version::new(0, 1, 1)).is_err());
    }

    fn release(assets: &[&str]) -> Release {
        let assets = assets
            .iter()
            .map(|n| Asset {
                name: n.to_string(),
                url: String::new(),
                size: 1,
                sha256: None,
                signature: None,
            })
            .collect();
        Release {
            version: Version::new(9, 0, 0),
            notes: String::new(),
            page: String::new(),
            assets,
        }
    }

    #[test]
    fn diagnostics_backend_names() {
        let r = release(&[
            "verilume-windows-x64.zip",
            "verilume-setup-windows-x64.exe",
            "verilume-linux-x64.AppImage",
        ]);
        let replace = |name: &str| Method::Replace {
            asset: r.asset(name).unwrap().clone(),
            exe: PathBuf::from("verilume"),
        };
        assert_eq!(
            backend_name(&replace("verilume-windows-x64.zip")),
            "archive replacement"
        );
        assert_eq!(
            backend_name(&replace("verilume-linux-x64.AppImage")),
            "AppImage replacement"
        );
        assert_eq!(
            backend_name(&Method::Installer {
                asset: r.asset("verilume-setup-windows-x64.exe").unwrap().clone()
            }),
            "Windows installer"
        );
        assert_eq!(backend_name(&Method::Manual), "manual download");
        for (m, want) in [
            (Manager::Cargo, "package (cargo)"),
            (Manager::Scoop, "package (Scoop)"),
            (Manager::Homebrew, "package (Homebrew)"),
            (Manager::HomebrewCask, "package (Homebrew cask)"),
            (Manager::Aur, "package (AUR)"),
            (Manager::Deb, "package (.deb)"),
            (Manager::Rpm, "package (.rpm)"),
            (Manager::RpmZypper, "package (.rpm)"),
        ] {
            assert_eq!(backend_name(&Method::Package(m)), want);
        }
        assert!(!local_backend().is_empty());
    }

    #[test]
    fn update_method() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join(EXE_NAME);
        let all = release(&[
            "verilume-setup-windows-x64.exe",
            "verilume-windows-x64.zip",
            "verilume-linux-x64.tar.gz",
            "verilume-macos-arm64.tar.gz",
            "verilume-macos-x64.tar.gz",
        ]);
        match (method(&all, &exe), ARCHIVE_ASSET) {
            (Method::Replace { asset, exe: e }, Some(name)) => {
                assert_eq!((asset.name.as_str(), e), (name, exe.clone()))
            }
            (Method::Manual, None) => {}
            (m, _) => panic!("unexpected {m:?}"),
        }
        assert_eq!(method(&release(&[]), &exe), Method::Manual);
        if cfg!(windows) {
            fs::write(dir.path().join("unins000.exe"), b"").unwrap();
            assert!(
                matches!(method(&all, &exe), Method::Installer { asset } if asset.name == INSTALLER_ASSET)
            );
            assert_eq!(
                method(&release(&["verilume-windows-x64.zip"]), &exe),
                Method::Manual
            );
        }
    }

    #[test]
    fn package_managers_and_appimages() {
        let root = tempfile::tempdir().unwrap();
        let r = root.path();
        let all = release(&[
            "verilume-windows-x64.zip",
            "verilume-linux-x64.tar.gz",
            "verilume-linux-x64.AppImage",
            "verilume-macos-arm64.tar.gz",
            "verilume-macos-x64.tar.gz",
        ]);
        let pm = |exe: &Path| match method_in(&all, exe, false, r) {
            Method::Package(m) => Some(m),
            _ => None,
        };
        // Scoop: its manifest and install record beside the executable.
        let scoop = r.join("scoop/apps/verilume/0.8.0");
        fs::create_dir_all(&scoop).unwrap();
        assert_eq!(pm(&scoop.join(EXE_NAME)), None);
        fs::write(scoop.join("manifest.json"), b"{}").unwrap();
        fs::write(scoop.join("install.json"), b"{}").unwrap();
        assert_eq!(pm(&scoop.join(EXE_NAME)), Some(Manager::Scoop));
        // Homebrew: the formula's keg, and the cask's app with its Caskroom record.
        assert_eq!(
            pm(&r.join("opt/homebrew/Cellar/verilume/0.8.0/bin/verilume")),
            Some(Manager::Homebrew)
        );
        assert_eq!(
            pm(&r.join("opt/homebrew/Cellar/other/1.0/bin/verilume")),
            None
        );
        let app = r.join("Applications/Verilume.app/Contents/MacOS/verilume");
        assert_eq!(pm(&app), None);
        fs::create_dir_all(r.join("opt/homebrew/Caskroom/verilume-app/0.8.0")).unwrap();
        assert_eq!(pm(&app), Some(Manager::HomebrewCask));
        // /usr/bin: the .deb's file list, or the AUR package in pacman's database.
        let usr_bin = r.join("usr").join("bin").join("verilume");
        assert_eq!(pm(&usr_bin), None);
        fs::create_dir_all(r.join("var/lib/dpkg/info")).unwrap();
        fs::write(
            r.join("var/lib/dpkg/info/verilume.list"),
            b"/usr/bin/verilume\n",
        )
        .unwrap();
        assert_eq!(pm(&usr_bin), Some(Manager::Deb));
        fs::create_dir_all(r.join("var/lib/pacman/local/verilume-bin-0.8.0-1")).unwrap();
        assert_eq!(pm(&usr_bin), Some(Manager::Aur));
        // The .rpm's license, which counts only on a system with an rpm database.
        let rpm = r.join("rpm-system");
        let rpm_bin = rpm.join("usr/bin/verilume");
        let rpm_pm = || match method_in(&all, &rpm_bin, false, &rpm) {
            Method::Package(m) => Some(m),
            _ => None,
        };
        fs::create_dir_all(rpm.join("usr/share/licenses/verilume")).unwrap();
        fs::write(rpm.join("usr/share/licenses/verilume/LICENSE"), b"MIT").unwrap();
        assert_eq!(rpm_pm(), None);
        fs::create_dir_all(rpm.join("usr/lib/sysimage/rpm")).unwrap();
        assert_eq!(rpm_pm(), Some(Manager::Rpm));
        // openSUSE: the same package, installed with zypper.
        fs::create_dir_all(rpm.join("usr/bin")).unwrap();
        fs::write(rpm.join("usr/bin/zypper"), b"").unwrap();
        assert_eq!(rpm_pm(), Some(Manager::RpmZypper));
        assert_eq!(pm(&r.join("home/me/bin/verilume")), None);
        // An AppImage is replaced by the release's AppImage, wherever it is.
        let image = r.join("home/me/Apps/verilume-linux-x64.AppImage");
        assert!(
            matches!(method_in(&all, &image, true, r), Method::Replace { asset, exe } if asset.name == APPIMAGE_ASSET && exe == image)
        );
        assert_eq!(
            method_in(&release(&["verilume-linux-x64.tar.gz"]), &image, true, r),
            Method::Manual
        );
        for m in [
            Manager::Cargo,
            Manager::Scoop,
            Manager::Homebrew,
            Manager::HomebrewCask,
            Manager::Aur,
            Manager::Deb,
            Manager::Rpm,
            Manager::RpmZypper,
        ] {
            assert!(m.command().contains("verilume") && !m.name().is_empty());
        }
    }

    #[test]
    fn an_appimage_is_found_only_from_inside_it() {
        let mount = tempfile::tempdir().unwrap();
        let exe = fs::canonicalize(mount.path())
            .unwrap()
            .join("usr/bin/verilume");
        let os = |p: &Path| Some(p.as_os_str().to_owned());
        let file = PathBuf::from("me").join("verilume.AppImage");
        assert_eq!(
            appimage_of(&exe, os(mount.path()), os(&file)),
            Some(file.clone())
        );
        // Started from another AppImage (say a terminal), which set the variables for itself.
        assert_eq!(
            appimage_of(Path::new("/usr/bin/verilume"), os(mount.path()), os(&file)),
            None
        );
        assert_eq!(appimage_of(&exe, None, os(&file)), None);
        assert_eq!(appimage_of(&exe, os(Path::new("")), os(&file)), None);
    }

    #[test]
    fn a_failed_appimage_download_leaves_the_appimage_alone() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("verilume.AppImage");
        fs::write(&image, b"old").unwrap();
        let new = b"new appimage";
        let src = dir.path().join("served");
        fs::write(&src, new).unwrap();
        let url = format!("file://{}", src.display());
        let asset = Asset {
            name: APPIMAGE_ASSET.into(),
            url,
            size: new.len() as u64,
            sha256: None,
            signature: None,
        };
        // No network here: a file:// URL fails in ureq, and the old file must be left alone.
        let r = update_exe(&asset, &image, &Progress::default(), &CancelToken::new());
        assert!(r.is_err());
        assert_eq!(fs::read(&image).unwrap(), b"old");
        assert!(!sibling(&image, ".new").exists());
    }

    fn zip_with(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        for (name, data) in entries {
            w.start_file(
                *name,
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated),
            )
            .unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    fn tar_gz_with(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut b = tar::Builder::new(flate2::write::GzEncoder::new(
            Vec::new(),
            flate2::Compression::fast(),
        ));
        for (name, data) in entries {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o755);
            h.set_cksum();
            b.append_data(&mut h, name, *data).unwrap();
        }
        b.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn extracts_the_executable() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out");
        let bench = format!(
            "verilume-x/verilume-bench{}",
            if cfg!(windows) { ".exe" } else { "" }
        );
        let main = format!("verilume-x/{EXE_NAME}");
        let entries: [(&str, &[u8]); 3] = [
            ("verilume-x/README.md", b"readme"),
            (&bench, b"bench"),
            (&main, b"the new exe"),
        ];
        for (name, data) in [
            ("a.zip", zip_with(&entries)),
            ("a.tar.gz", tar_gz_with(&entries)),
        ] {
            let archive = dir.path().join(name);
            fs::write(&archive, data).unwrap();
            extract_exe(&archive, &out).unwrap();
            assert_eq!(fs::read(&out).unwrap(), b"the new exe", "{name}");
        }
        let archive = dir.path().join("b.zip");
        fs::write(&archive, zip_with(&entries[..2])).unwrap();
        assert!(extract_exe(&archive, &out)
            .unwrap_err()
            .contains("does not contain"));
        fs::write(&archive, b"not a zip").unwrap();
        assert!(extract_exe(&archive, &out)
            .unwrap_err()
            .contains("Could not unpack"));
    }

    #[test]
    fn swaps_the_executable() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join(EXE_NAME);
        let staged = sibling(&exe, ".new");
        fs::write(&exe, b"old").unwrap();
        fs::write(&staged, b"new").unwrap();
        install_exe(&staged, &exe).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"new");
        assert!(!staged.exists());
        assert_eq!(fs::read(sibling(&exe, ".old")).is_ok(), cfg!(windows));
        cleanup(&exe);
        assert!(!sibling(&exe, ".old").exists() && exe.exists());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn finds_the_macos_app_bundle() {
        assert_eq!(
            macos_app_bundle(Path::new(
                "/Applications/Verilume.app/Contents/MacOS/verilume"
            )),
            Some(PathBuf::from("/Applications/Verilume.app"))
        );
        assert_eq!(macos_app_bundle(Path::new("/usr/local/bin/verilume")), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn updates_a_macos_app_bundle_and_keeps_it_signed() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;

        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("Verilume.app");
        let macos = app.join("Contents/MacOS");
        let exe = macos.join(EXE_NAME);
        fs::create_dir_all(&macos).unwrap();
        fs::write(
            app.join("Contents/Info.plist"),
            r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Verilume</string>
<key>CFBundleExecutable</key><string>verilume</string>
<key>CFBundleIdentifier</key><string>io.github.guangzhuwu.verilume.test</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>1.0</string>
<key>CFBundleVersion</key><string>1</string>
</dict></plist>"#,
        )
        .unwrap();
        let put = |src: &str, dst: &Path| {
            fs::copy(src, dst).unwrap();
            fs::set_permissions(dst, fs::Permissions::from_mode(0o755)).unwrap();
        };
        put("/usr/bin/true", &exe);
        let sign = Command::new("/usr/bin/codesign")
            .args(["--force", "--sign", "-", "--timestamp=none"])
            .arg(&app)
            .output()
            .unwrap();
        assert!(
            sign.status.success(),
            "{}",
            String::from_utf8_lossy(&sign.stderr)
        );

        let staged = sibling(&app, ".new");
        put("/bin/echo", &staged);
        install_signed_app_exe(&staged, &exe, &app).unwrap();
        let out = Command::new(&exe).arg("updated").output().unwrap();
        assert_eq!(out.stdout, b"updated\n");
        assert!(!staged.exists());
        assert!(!sibling(&app, ".old").exists());
        // Nothing temporary inside the bundle or next to it may remain sealed or unsealed.
        assert_eq!(fs::read_dir(&macos).unwrap().count(), 1);
        let verify = Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(&app)
            .output()
            .unwrap();
        assert!(
            verify.status.success(),
            "{}",
            String::from_utf8_lossy(&verify.stderr)
        );
    }

    #[test]
    fn whats_new_section() {
        let notes = "Intro\n\n## What’s new in 0.2.0\n\n- A\n### Detail\n- B\n\n## Which file do I need?\n| x |\n";
        assert_eq!(whats_new(notes), "- A\n### Detail\n- B");
        assert_eq!(whats_new("## What's Changed\n* C\n"), "* C");
        assert_eq!(whats_new("Just text\n"), "Just text");
    }

    #[test]
    fn notes_markdown() {
        let md = concat!(
            "## Fixes\n\n- **Icon** in `verilume.exe`, see [the docs](https://x/d \"t\").\n",
            "  continued\n  - nested\n1. first\n\nSome text\nmore text <https://a/b>.\n\n",
            "![shot](https://x/i.png)\n\n",
            "| Platform | File |\n| --- | :---: |\n| Linux | [`a.tar.gz`](https://x/a) |\n\n",
            "```\ncode\n```\nhttps://x/y.\n\n",
            "Write to <ops@x.example> or press@x.example.\n\n",
            "The mirror at www.x.example/dl serves it and <www.y.example> stays.\n\n",
            "The ~~old~~ and ~~**gone**~~ and ~single~ names are struck.\n",
            "----\nDivided by a long run stays its own block.\n\n",
            "~~~sh\nlet a = 1\n```\n~~~\n\nTilde fence done."
        );
        let t = |s: &str| Span::Text(s.into());
        assert_eq!(
            parse_notes(md),
            vec![
                Block::Heading(vec![t("Fixes")]),
                Block::Item(
                    0,
                    vec![
                        Span::Strong("Icon".into()),
                        t(" in "),
                        Span::Code("verilume.exe".into()),
                        t(", see "),
                        Span::Link("the docs".into(), "https://x/d".into()),
                        t(". continued")
                    ]
                ),
                Block::Item(1, vec![t("nested")]),
                Block::Item(0, vec![t("1. first")]),
                Block::Paragraph(vec![
                    t("Some text more text "),
                    Span::Link("https://a/b".into(), "https://a/b".into()),
                    t(".")
                ]),
                // A picture in the notes is shown by the words written for it, under its address.
                Block::Paragraph(vec![Span::Link("shot".into(), "https://x/i.png".into(),)]),
                Block::Item(
                    0,
                    vec![
                        t("Linux · "),
                        Span::Link("a.tar.gz".into(), "https://x/a".into())
                    ]
                ),
                Block::Code("code\n".into()),
                Block::Paragraph(vec![
                    Span::Link("https://x/y".into(), "https://x/y".into()),
                    t(".")
                ]),
                // An email in the notes opens a letter under `mailto:`, bracketed or written bare.
                Block::Paragraph(vec![
                    t("Write to "),
                    Span::Link("ops@x.example".into(), "mailto:ops@x.example".into()),
                    t(" or "),
                    Span::Link("press@x.example".into(), "mailto:press@x.example".into()),
                    t(".")
                ]),
                // An address written without its scheme is a link over the scheme it lacks. One
                // standing inside brackets is the notes naming an address, not pointing at it.
                Block::Paragraph(vec![
                    t("The mirror at "),
                    Span::Link("www.x.example/dl".into(), "https://www.x.example/dl".into()),
                    t(" serves it and <www.y.example> stays.")
                ]),
                // A pair of tildes strikes its words, keeping the word a pair of stars set; one
                // tilde is a file's own punctuation and shows as it was written.
                Block::Paragraph(vec![
                    t("The "),
                    Span::Strike("old".into()),
                    t(" and "),
                    Span::Strike("gone".into()),
                    t(" and ~single~ names are struck."),
                ]),
                // A line of marks divides the notes instead of joining the words written around it,
                // which is the reading the pane gives the same line.
                Block::Paragraph(vec![t("Divided by a long run stays its own block.")]),
                // A note whose fence opens with tildes shuts on tildes, so the backticks it holds
                // are its own text rather than its frame.
                Block::Code("let a = 1\n```\n".into()),
                Block::Paragraph(vec![t("Tilde fence done.")]),
            ]
        );
    }

    fn signing_key() -> (Vec<u8>, String) {
        use base64::Engine as _;
        use ring::signature::KeyPair as _;
        let rng = ring::rand::SystemRandom::new();
        let pkcs8 = ring::signature::Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
        let pair = ring::signature::Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
        let public = base64::engine::general_purpose::STANDARD.encode(pair.public_key().as_ref());
        (pkcs8.as_ref().to_vec(), public)
    }

    fn sign(pkcs8: &[u8], payload: &[u8]) -> String {
        use base64::Engine as _;
        let pair = ring::signature::Ed25519KeyPair::from_pkcs8(pkcs8).unwrap();
        base64::engine::general_purpose::STANDARD.encode(pair.sign(payload).as_ref())
    }

    #[test]
    fn a_valid_signature_verifies_and_reports_its_key_id() {
        let (private, public) = signing_key();
        let ring_text = format!("test-2026 2026-01-01 - {public}\n");
        let keys = parse_keyring(&ring_text).unwrap();
        let payload = b"the release archive";
        let sig = sign(&private, payload);
        assert_eq!(
            verify_signature(&keys, payload, &sig, "2026-06-01").unwrap(),
            "test-2026"
        );
    }

    #[test]
    fn a_tampered_payload_fails() {
        let (private, public) = signing_key();
        let ring_text = format!("test-2026 2026-01-01 - {public}\n");
        let keys = parse_keyring(&ring_text).unwrap();
        let sig = sign(&private, b"the release archive");
        let err = verify_signature(&keys, b"the tampered archive", &sig, "2026-06-01").unwrap_err();
        assert!(err.contains("signature"), "{err}");
    }

    #[test]
    fn a_signature_from_a_key_outside_the_keyring_fails() {
        let (private, _) = signing_key();
        let (_, known_public) = signing_key();
        let ring_text = format!("known 2026-01-01 - {known_public}\n");
        let keys = parse_keyring(&ring_text).unwrap();
        let sig = sign(&private, b"payload");
        let err = verify_signature(&keys, b"payload", &sig, "2026-06-01").unwrap_err();
        assert!(err.contains("signature"), "{err}");
    }

    #[test]
    fn both_keys_verify_during_rotation_and_retired_key_stops_after() {
        let (old_private, old_public) = signing_key();
        let (new_private, new_public) = signing_key();
        let ring_text =
            format!("old 2025-01-01 2026-07-01 {old_public}\nnew 2026-01-01 - {new_public}\n");
        let keys = parse_keyring(&ring_text).unwrap();
        let payload = b"payload";
        let old_sig = sign(&old_private, payload);
        let new_sig = sign(&new_private, payload);
        let during = "2026-06-30";
        assert_eq!(
            verify_signature(&keys, payload, &old_sig, during).unwrap(),
            "old"
        );
        assert_eq!(
            verify_signature(&keys, payload, &new_sig, during).unwrap(),
            "new"
        );
        let after = "2026-07-01";
        let err = verify_signature(&keys, payload, &old_sig, after).unwrap_err();
        assert!(err.contains("signature"), "{err}");
        assert_eq!(
            verify_signature(&keys, payload, &new_sig, after).unwrap(),
            "new"
        );
    }

    #[test]
    fn a_digest_only_substitute_is_reported_as_unauthenticated() {
        let payload = b"substituted update bytes";
        let digest = hex(&Sha256::digest(payload));
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let served = payload.to_vec();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut req = [0u8; 1024];
            let _ = std::io::Read::read(&mut stream, &mut req);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                served.len()
            );
            std::io::Write::write_all(&mut stream, head.as_bytes()).unwrap();
            std::io::Write::write_all(&mut stream, &served).unwrap();
        });
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("verilume.AppImage");
        fs::write(&dest, b"the installed version").unwrap();
        let asset = Asset {
            name: APPIMAGE_ASSET.into(),
            url: format!("http://{addr}/verilume.AppImage"),
            size: payload.len() as u64,
            sha256: Some(digest),
            signature: None,
        };
        let keys = bundled_keyring().unwrap();
        let err = download_verified(
            &asset,
            &dest,
            &Progress::default(),
            &CancelToken::new(),
            &keys,
            &today_utc(),
        )
        .unwrap_err();
        server.join().unwrap();
        assert!(err.contains("unauthenticated"), "{err}");
        assert_eq!(fs::read(&dest).unwrap(), b"the installed version");
        assert!(!sibling(&dest, ".part").exists());
    }

    fn table_statuses(table: &str) -> Vec<(String, String)> {
        table
            .lines()
            .filter_map(|line| {
                let line = line.trim();
                if !line.starts_with('|') {
                    return None;
                }
                let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
                if cells.len() != 4 {
                    return None;
                }
                let status = cells[1].to_ascii_lowercase();
                matches!(status.as_str(), "published" | "staged" | "not started")
                    .then(|| (cells[0].to_ascii_lowercase(), status))
            })
            .collect()
    }

    fn channel_aliases(channel: &str) -> &'static [&'static str] {
        match channel {
            "aur" => &["aur", "verilume-bin"],
            "homebrew cask" => &["homebrew cask", "brew install --cask", "verilume-app"],
            "homebrew tap" => &["homebrew tap", "homebrew", "brew install"],
            "scoop bucket" => &["scoop"],
            "winget" => &["winget"],
            "crates.io" => &["crates.io", "cargo install verilume"],
            "vs code marketplace" => &["vs code marketplace", "marketplace.visualstudio"],
            "open vsx" => &["open vsx", "open-vsx"],
            "github issues" => &["issue tracker", "github issues"],
            "github discussions" => &["github discussions"],
            _ => &[],
        }
    }

    fn has_conditional_context(paragraph: &str) -> bool {
        let words: Vec<&str> = paragraph
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        const MARKERS: &[&str] = &[
            "not",
            "no",
            "never",
            "until",
            "once",
            "if",
            "when",
            "after",
            "before",
            "require",
            "requires",
            "template",
            "staged",
            "planned",
            "would",
            "will",
            "while",
            "prerequisite",
            "submit",
            "submitted",
            "exists",
            "enabled",
            "yet",
        ];
        words.iter().any(|w| MARKERS.contains(w))
            || paragraph.contains("尚未")
            || paragraph.contains("未发布")
    }

    /// False installability claims in `doc` against the statuses in `table`.
    pub(super) fn channel_claim_problems(table: &str, doc_name: &str, doc: &str) -> Vec<String> {
        let statuses = table_statuses(table);
        let mut problems = Vec::new();
        for paragraph in doc.split("\n\n") {
            let trimmed = paragraph.trim();
            if trimmed.is_empty() || trimmed.lines().all(|l| l.trim_start().starts_with('|')) {
                continue;
            }
            let lower = trimmed.to_ascii_lowercase();
            let claims = [
                "is published",
                "are published",
                "is available",
                "are available",
                "is installable",
                "are installable",
                "update to them",
                "updates to them",
                "pick up the new version",
                "picks up the new version",
                "scoop install",
                "brew install",
                "winget install",
                "cargo install verilume",
            ];
            if !claims.iter().any(|c| lower.contains(c)) || has_conditional_context(&lower) {
                continue;
            }
            for (channel, status) in &statuses {
                if status == "published" {
                    continue;
                }
                if channel_aliases(channel)
                    .iter()
                    .any(|alias| lower.contains(alias))
                {
                    problems.push(format!(
                        "{doc_name}: presents {channel} ({status}) as installable"
                    ));
                }
            }
        }
        problems
    }

    #[test]
    fn docs_never_present_a_staged_channel_as_installable() {
        const TABLE: &str = include_str!("../DISTRIBUTION.md");
        const DOCS: &[(&str, &str)] = &[
            ("README.md", include_str!("../README.md")),
            ("README.zh.md", include_str!("../README.zh.md")),
            ("SECURITY.md", include_str!("../SECURITY.md")),
            ("CONTRIBUTING.md", include_str!("../CONTRIBUTING.md")),
            ("FEATURES.md", include_str!("../FEATURES.md")),
            ("USAGE.md", include_str!("../USAGE.md")),
            ("FORMATS.md", include_str!("../FORMATS.md")),
            ("DISTRIBUTION.md", TABLE),
            (
                "packaging/README.md",
                include_str!("../packaging/README.md"),
            ),
        ];
        for (name, doc) in DOCS {
            let problems = channel_claim_problems(TABLE, name, doc);
            assert!(problems.is_empty(), "{problems:?}");
        }
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join("README-copy.md");
        fs::write(
            &copy,
            format!(
                "{}\n\nScoop is available for every platform.\n",
                include_str!("../README.md")
            ),
        )
        .unwrap();
        let false_claim = fs::read_to_string(&copy).unwrap();
        let problems = channel_claim_problems(TABLE, "README-copy.md", &false_claim);
        assert!(
            problems
                .iter()
                .any(|p| p.contains("scoop bucket") && p.contains("staged")),
            "{problems:?}"
        );
    }

    /// Downloads the real latest release for this platform and unpacks it. Needs the network:
    /// `cargo test --lib update -- --ignored`.
    #[test]
    #[ignore]
    fn live_download() {
        let releases = check(Version::new(0, 0, 0)).unwrap();
        let latest = &releases[0];
        println!(
            "latest {} with {} assets",
            latest.version,
            latest.assets.len()
        );
        let asset = latest.asset(ARCHIVE_ASSET.unwrap()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join(EXE_NAME);
        fs::write(&exe, b"old").unwrap();
        update_exe(asset, &exe, &Progress::default(), &CancelToken::new()).unwrap();
        assert!(fs::metadata(&exe).unwrap().len() > 1 << 20);
        assert!(
            !sibling(&exe, ".update.zip").exists() && !sibling(&exe, ".update.tar.gz").exists()
        );
    }
}
