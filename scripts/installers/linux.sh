#!/usr/bin/env bash
set -euo pipefail

if [[ $# != 3 || "$(uname -s)" != Linux || "$(dpkg --print-architecture)" != amd64 ]]; then
  echo 'Usage on Debian/Ubuntu amd64: linux.sh BINARY_DIR VERSION OUTPUT_DIR' >&2
  exit 2
fi
binary_dir="$(cd "$1" && pwd)"
version="$2"
deb_version="${version/-/\~}"
dpkg --validate-version "$deb_version"
mkdir -p "$3"
output="$(cd "$3" && pwd)"
project="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
name="opentheremin-bridge_${version}_amd64.deb"
scratch="$(mktemp -d)"
trap 'rm -rf -- "$scratch"' EXIT
root="$scratch/root"
mkdir -p "$root/DEBIAN" "$root/usr/bin" "$root/usr/share/applications" \
  "$root/usr/share/doc/opentheremin-bridge"
install -m 755 "$binary_dir/opentheremin-bridge" "$root/usr/bin/"
install -m 755 "$binary_dir/opentheremin-bridge-gui" "$root/usr/bin/"
install -m 644 "$project/LICENSE" "$root/usr/share/doc/opentheremin-bridge/copyright"
install -m 644 "$project/docs/releasing.md" "$root/usr/share/doc/opentheremin-bridge/"

cat > "$root/DEBIAN/control" <<EOF
Package: opentheremin-bridge
Version: $deb_version
Architecture: amd64
Section: sound
Priority: optional
Maintainer: OpenTheremin Bridge contributors <fantuz@users.noreply.github.com>
Depends: libc6 (>= 2.35), libgcc-s1, libasound2 | libasound2t64, libudev1, libegl1, libgl1, libwayland-client0, libwayland-cursor0, libwayland-egl1, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxkbcommon0, libxkbcommon-x11-0, libxrandr2
Recommends: libgl1-mesa-dri
Homepage: https://github.com/fantuz/OpenTheremin-Bridge
Description: USB serial to MIDI bridge for OpenTheremin
 Forwards OpenTheremin V4 USB serial MIDI to an ALSA Sequencer
 destination. Includes a desktop app and a command-line interface.
EOF
cat > "$root/usr/share/applications/io.github.fantuz.OpenThereminBridge.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=OpenTheremin Bridge
Comment=Route OpenTheremin USB MIDI to an ALSA destination
Exec=opentheremin-bridge-gui
TryExec=opentheremin-bridge-gui
Terminal=false
Categories=AudioVideo;Audio;Midi;
EOF
dpkg-deb --root-owner-group --build "$root" "$output/$name"
[[ "$(dpkg-deb --field "$output/$name" Architecture)" == amd64 ]]
[[ "$(dpkg-deb --field "$output/$name" Version)" == "$deb_version" ]]
dpkg-deb --extract "$output/$name" "$scratch/extracted"
prefix="$scratch/extracted/usr"
cmp "$binary_dir/opentheremin-bridge" "$prefix/bin/opentheremin-bridge"
cmp "$binary_dir/opentheremin-bridge-gui" "$prefix/bin/opentheremin-bridge-gui"
desktop-file-validate "$prefix/share/applications/io.github.fantuz.OpenThereminBridge.desktop"
[[ "$(timeout 10 "$prefix/bin/opentheremin-bridge" --version)" == "opentheremin-bridge $version" ]]
[[ "$(env -u WAYLAND_DISPLAY LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -a \
  timeout 20 "$prefix/bin/opentheremin-bridge-gui" --smoke-window)" == 'OpenTheremin Bridge GUI ready' ]]

(cd "$output" && sha256sum "$name" > "$name.sha256")
printf 'Debian package payload and window smoke passed: %s\n' "$output/$name"
