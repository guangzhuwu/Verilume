#!/usr/bin/env bash
# Builds an AppImage from release binaries: build-appimage.sh BIN_DIR OUT.AppImage
# Downloads appimagetool; runs it without FUSE (--appimage-extract-and-run).
set -euo pipefail
bin="$1"
out="$2"
here="$(cd "$(dirname "$0")" && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
app="$work/Verilume.AppDir"

install -Dm755 "$bin/verilume" "$app/usr/bin/verilume"
install -Dm755 "$bin/verilume-cli" "$app/usr/bin/verilume-cli"
install -Dm644 "$here/verilume.desktop" "$app/usr/share/applications/verilume.desktop"
install -Dm644 "$here/../../assets/icon-256.png" "$app/usr/share/icons/hicolor/256x256/apps/verilume.png"
cp "$here/verilume.desktop" "$app/verilume.desktop"
cp "$here/../../assets/icon-256.png" "$app/verilume.png"
# The AppImage catalog's page and software centres show its description and screenshots. The
# older .appdata.xml ending: the catalog takes the summary only from such a file, and its test
# fails on any appstreamcli warning, so the name is the component's id. (appimagetool looks for
# verilume.appdata.xml instead and only warns that it found none.)
bash "$here/metainfo.sh" "$app/usr/share/metainfo/io.github.guangzhuwu.verilume.appdata.xml"

# The window libraries are loaded at run time, not linked, so nothing lists them. A desktop
# without Qt or GNOME may have no libxkbcommon-x11, and Verilume then quits at start on X11
# ("Library libxkbcommon-x11.so could not be loaded"), so it comes in the AppImage, with
# libxkbcommon (the two share private structures and must be one version) and libxcb-xkb, which
# it needs. libX11, libxcb, libGL and libwayland every desktop has; AppImages leave those to
# the system.
# awk reads to the end: leaving early would kill ldconfig with SIGPIPE, and pipefail then stops
# the script (exit 141) whenever ldconfig had not written everything yet (the v0.19.0 build).
for lib in libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1; do
  src="$(ldconfig -p | awk -v n="$lib" '$1 == n && /x86-64/ && f == "" { f = $NF } END { print f }')"
  [ -n "$src" ] || { echo "build-appimage.sh: $lib is not installed (libxkbcommon-x11-0)" >&2; exit 1; }
  install -Dm644 "$(readlink -f "$src")" "$app/usr/lib/$lib"
  patchelf --set-rpath '$ORIGIN' "$app/usr/lib/$lib"
done
# Found through the binary's run path, not LD_LIBRARY_PATH, which the programs Verilume starts
# (ssh, the browser, your own tools) would inherit and load these libraries too.
patchelf --set-rpath '$ORIGIN/../lib' "$app/usr/bin/verilume"

cat > "$app/AppRun" <<'EOF'
#!/bin/sh
here="$(dirname "$(readlink -f "$0")")"
exec "$here/usr/bin/verilume" "$@"
EOF
chmod +x "$app/AppRun"

tool="$work/appimagetool"
curl -fsSL -o "$tool" https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
chmod +x "$tool"
# Update information: AppImageUpdate and similar tools look up the newest GitHub release and
# download only the blocks that changed, using the .zsync file written next to the AppImage
# (it goes into the release with it). Verilume's own update check works without it.
name="$(basename "$out")"
(cd "$(dirname "$out")" && ARCH=x86_64 "$tool" --appimage-extract-and-run -u "gh-releases-zsync|guangzhuwu|Verilume|latest|$name.zsync" "$app" "$out")
[ -s "$out.zsync" ] || { echo "build-appimage.sh: appimagetool wrote no $name.zsync" >&2; exit 1; }
