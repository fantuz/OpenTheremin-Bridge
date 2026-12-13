#!/usr/bin/env bash
set -euo pipefail

if [[ $# -lt 3 || $# -gt 4 || "$(uname -s)" != Linux || "$(dpkg --print-architecture)" != amd64 ||
  ( $# == 4 && ${4:-} != --smoke-install ) ]]; then
  echo 'Usage on Debian/Ubuntu amd64: linux.sh BINARY_DIR VERSION OUTPUT_DIR [--smoke-install]' >&2
  exit 2
fi
smoke=${4:-}
if [[ "$smoke" == --smoke-install && ${GITHUB_ACTIONS:-} != true ]]; then
  echo 'The install smoke test requires a disposable GitHub Actions runner.' >&2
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
package=opentheremin-bridge
desktop_file=share/applications/io.github.fantuz.OpenThereminBridge.desktop
companion=share/opentheremin-bridge/phone-theremin.html
launcher=share/applications/io.github.fantuz.OpenThereminBridge.Phone.desktop
scratch="$(mktemp -d)"
purge_on_exit=false
cleanup() {
  local status=$?
  if [[ "$purge_on_exit" == true ]] && dpkg-query -W "$package" >/dev/null 2>&1; then
    sudo apt-get purge -y "$package" || status=1
  fi
  rm -rf -- "$scratch" || status=1
  exit "$status"
}
trap cleanup EXIT
root="$scratch/root"
mkdir -p "$root/DEBIAN" "$root/usr/bin" "$root/usr/share/applications" \
  "$root/usr/share/doc/opentheremin-bridge"
install -m 755 "$binary_dir/opentheremin-bridge" "$root/usr/bin/"
install -m 755 "$binary_dir/opentheremin-bridge-gui" "$root/usr/bin/"
install -m 644 "$project/LICENSE" "$root/usr/share/doc/opentheremin-bridge/copyright"
install -m 644 "$project/docs/releasing.md" "$root/usr/share/doc/opentheremin-bridge/"
install -Dm 644 "$project/companion/phone-theremin.html" "$root/usr/$companion"

cat > "$root/DEBIAN/control" <<EOF
Package: opentheremin-bridge
Version: $deb_version
Architecture: amd64
Section: sound
Priority: optional
Maintainer: OpenTheremin Bridge contributors <fantuz@users.noreply.github.com>
Depends: libc6 (>= 2.35), libgcc-s1, libasound2 | libasound2t64, libudev1, libegl1, libgl1, libwayland-client0, libwayland-cursor0, libwayland-egl1, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxkbcommon0, libxkbcommon-x11-0, libxrandr2
Recommends: libgl1-mesa-dri, xdg-utils
Homepage: https://github.com/fantuz/OpenTheremin-Bridge
Description: USB serial to MIDI bridge for OpenTheremin
 Forwards OpenTheremin V4 USB serial MIDI to an ALSA Sequencer
 destination. Includes a desktop app and a command-line interface.
EOF
cat > "$root/usr/$desktop_file" <<'EOF'
[Desktop Entry]
Type=Application
Name=OpenTheremin Bridge
Comment=Route OpenTheremin USB MIDI to an ALSA destination
Exec=opentheremin-bridge-gui
TryExec=opentheremin-bridge-gui
Terminal=false
Categories=AudioVideo;Audio;Midi;
EOF
cat > "$root/usr/$launcher" <<EOF
[Desktop Entry]
Type=Application
Name=OpenTheremin Bridge - Phone Theremin
Comment=Open the phone and desktop theremin in your browser
Exec=xdg-open /usr/$companion
TryExec=xdg-open
Terminal=false
Categories=AudioVideo;Audio;Midi;
EOF
dpkg-deb --root-owner-group --build "$root" "$output/$name"
[[ "$(dpkg-deb --field "$output/$name" Architecture)" == amd64 ]]
[[ "$(dpkg-deb --field "$output/$name" Version)" == "$deb_version" ]]
dpkg-deb --extract "$output/$name" "$scratch/extracted"
verify_payload() {
  local prefix=$1
  cmp "$binary_dir/opentheremin-bridge" "$prefix/bin/opentheremin-bridge"
  cmp "$binary_dir/opentheremin-bridge-gui" "$prefix/bin/opentheremin-bridge-gui"
  desktop-file-validate "$prefix/$desktop_file"
  desktop-file-validate "$prefix/$launcher"
  cmp "$project/companion/phone-theremin.html" "$prefix/$companion"
  grep -Fx 'Exec=opentheremin-bridge-gui' "$prefix/$desktop_file" >/dev/null
  grep -Fx 'TryExec=opentheremin-bridge-gui' "$prefix/$desktop_file" >/dev/null
  [[ "$(timeout 10 "$prefix/bin/opentheremin-bridge" --version)" == "opentheremin-bridge $version" ]]
  [[ "$(env -u WAYLAND_DISPLAY LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -a \
    timeout 20 "$prefix/bin/opentheremin-bridge-gui" --smoke-window)" == 'OpenTheremin Bridge GUI ready' ]]
}
verify_payload "$scratch/extracted/usr"

if [[ "$smoke" == --smoke-install ]]; then
  installed_files=(/usr/bin/opentheremin-bridge /usr/bin/opentheremin-bridge-gui "/usr/$desktop_file"
                   "/usr/$launcher" "/usr/$companion")
  if dpkg-query -W "$package" >/dev/null 2>&1; then
    echo "The smoke test requires a runner without an existing $package package." >&2
    exit 1
  fi
  for file in "${installed_files[@]}"; do
    if [[ -e "$file" || -L "$file" ]]; then
      echo "The smoke test would overwrite an existing file: $file" >&2
      exit 1
    fi
  done

  purge_on_exit=true
  sudo apt-get install -y --no-install-recommends "$output/$name"
  [[ "$(dpkg-query -W -f='${db:Status-Status} ${Version}' "$package")" == "installed $deb_version" ]]
  registered_files="$(dpkg-query --listfiles "$package")"
  for file in "${installed_files[@]}"; do
    grep -Fx "$file" <<< "$registered_files" >/dev/null
  done
  verify_payload /usr

  sudo apt-get purge -y "$package"
  if dpkg-query -W "$package" >/dev/null 2>&1; then
    echo "The package is still registered after purge: $package" >&2
    exit 1
  fi
  for file in "${installed_files[@]}"; do
    if [[ -e "$file" || -L "$file" ]]; then
      echo "The purge left a package file: $file" >&2
      exit 1
    fi
  done
  purge_on_exit=false
  printf 'Debian APT install, installed window and purge passed: %s\n' "$output/$name"
fi

(cd "$output" && sha256sum "$name" > "$name.sha256")
printf 'Debian package payload and window smoke passed: %s\n' "$output/$name"
