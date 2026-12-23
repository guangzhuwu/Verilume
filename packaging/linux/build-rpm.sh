#!/usr/bin/env bash
# Builds a .rpm from release binaries: build-rpm.sh VERSION BIN_DIR OUT.rpm
# The same files as the .deb (build-deb.sh), for Fedora, RHEL and openSUSE; needs rpmbuild.
set -euo pipefail
version="$1"
bin="$(cd "$2" && pwd)"
out="$3"
here="$(cd "$(dirname "$0")" && pwd)"
top="$(mktemp -d)"
trap 'rm -rf "$top"' EXIT

stage="$top/stage"
install -Dm755 "$bin/verilume" "$stage/usr/bin/verilume"
install -Dm755 "$bin/verilume-cli" "$stage/usr/bin/verilume-cli"
install -Dm644 "$here/verilume.desktop" "$stage/usr/share/applications/verilume.desktop"
install -Dm644 "$here/../../assets/icon-256.png" "$stage/usr/share/icons/hicolor/256x256/apps/verilume.png"
# Where rpm-based systems keep licenses; the update check also tells an rpm install by it.
install -Dm644 "$here/../../LICENSE" "$stage/usr/share/licenses/verilume/LICENSE"
install -Dm644 "$here/../../LICENSE-PHOSPHOR" "$stage/usr/share/licenses/verilume/LICENSE-PHOSPHOR"
install -Dm644 "$here/../../NOTICE" "$stage/usr/share/licenses/verilume/NOTICE"
bash "$here/metainfo.sh" "$stage/usr/share/metainfo/io.github.guangzhuwu.verilume.metainfo.xml"

# libc and libgcc come from the binaries (rpm reads their ELF headers, glibc version included),
# so rpm refuses a system the binaries cannot start on. The window libraries are loaded at run
# time, not linked, so they are listed by hand, the same as the .deb's; by soname, which Fedora,
# RHEL and openSUSE all provide under their own package names.
requires="$(printf 'Requires: %s()(64bit)\n' libGL.so.1 libEGL.so.1 libX11.so.6 libX11-xcb.so.1 \
  libXcursor.so.1 libXi.so.6 libxkbcommon.so.0 libxkbcommon-x11.so.0 libwayland-client.so.0 \
  libwayland-egl.so.1)"

mkdir -p "$top/SPECS"
cat > "$top/SPECS/verilume.spec" <<EOF
Name: verilume
Version: $version
Release: 1
Summary: Text editor for huge files
License: MIT
URL: https://github.com/guangzhuwu/Verilume
BuildArch: x86_64
$requires
# Prebuilt and already stripped: no debuginfo package, no strip or other post-install passes.
%global debug_package %{nil}
%global __os_install_post %{nil}
%global _build_id_links none
# xz like the .deb: with rpmbuild's default (gzip) the package is 5 MB larger.
%global _binary_payload w6.xzdio

%description
Verilume opens 1-50+ GB files without loading them into memory: streaming search,
replace and atomic saves, log tools (levels, time histogram, merging logs),
CSV tables and JSON tools. Includes verilume-cli for scripts.

%install
cp -a "$stage/." %{buildroot}/

%files
/usr/bin/verilume
/usr/bin/verilume-cli
/usr/share/applications/verilume.desktop
/usr/share/icons/hicolor/256x256/apps/verilume.png
/usr/share/metainfo/io.github.guangzhuwu.verilume.metainfo.xml
%license /usr/share/licenses/verilume/LICENSE
%license /usr/share/licenses/verilume/LICENSE-PHOSPHOR
%license /usr/share/licenses/verilume/NOTICE
EOF

rpmbuild -bb --define "_topdir $top" "$top/SPECS/verilume.spec"
mkdir -p "$(dirname "$out")"
cp "$top"/RPMS/x86_64/verilume-*.rpm "$out"
