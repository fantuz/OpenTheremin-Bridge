#!/usr/bin/env bash
set -euo pipefail

if [[ $# != 3 || "$(uname -s)" != Darwin ]]; then
  echo 'Usage on macOS: macos.sh BINARY_DIR VERSION OUTPUT_DIR' >&2
  exit 2
fi
binary_dir="$(cd "$1" && pwd)"
version="$2"
mkdir -p "$3"
output="$(cd "$3" && pwd)"
project="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
arch="$(uname -m)"
case "$arch" in
  arm64) target=aarch64-apple-darwin ;;
  x86_64) target=x86_64-apple-darwin ;;
  *) echo "Unsupported macOS architecture: $arch" >&2; exit 2 ;;
esac
for binary in opentheremin-bridge opentheremin-bridge-gui; do
  if [[ "$(lipo -archs "$binary_dir/$binary")" != "$arch" ]]; then
    echo "Expected a native $arch build of $binary" >&2
    exit 1
  fi
done
name="opentheremin-bridge-v$version-$target.dmg"
scratch="$(mktemp -d)"
mount="$scratch/mounted"
mounted=false
cleanup() {
  if [[ "$mounted" == true ]]; then
    hdiutil detach "$mount" || return 1
  fi
  rm -rf -- "$scratch"
}
trap cleanup EXIT

app_name="OpenTheremin Bridge.app"
app="$scratch/image/$app_name"
contents="$app/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources"
install -m 755 "$binary_dir/opentheremin-bridge-gui" "$contents/MacOS/"
install -m 755 "$binary_dir/opentheremin-bridge" "$contents/MacOS/"
install -m 644 "$project/LICENSE" "$project/docs/releasing.md" "$contents/Resources/"
install -m 644 "$project/companion/phone-theremin.html" "$contents/Resources/"
install -m 644 "$project/companion/phone-theremin.html" "$scratch/image/"
short_version="${version%%[-+]*}"
cat > "$contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "https://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleExecutable</key><string>opentheremin-bridge-gui</string>
  <key>CFBundleIdentifier</key><string>io.github.fantuz.OpenThereminBridge</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>OpenTheremin Bridge</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$short_version</string>
  <key>CFBundleVersion</key><string>$short_version</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
plutil -lint "$contents/Info.plist"
codesign --force --sign - "$contents/MacOS/opentheremin-bridge"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
ln -s /Applications "$scratch/image/Applications"
hdiutil create -volname 'OpenTheremin Bridge' -srcfolder "$scratch/image" \
  -format UDZO "$output/$name"
hdiutil verify "$output/$name"

mkdir "$mount" "$scratch/Installed Applications"
hdiutil attach -readonly -nobrowse -mountpoint "$mount" "$output/$name"
mounted=true
[[ "$(readlink "$mount/Applications")" == /Applications ]]
installed="$scratch/Installed Applications/$app_name"
ditto "$mount/$app_name" "$installed"
cmp "$project/companion/phone-theremin.html" "$installed/Contents/Resources/phone-theremin.html"
cmp "$project/companion/phone-theremin.html" "$mount/phone-theremin.html"
hdiutil detach "$mount"
mounted=false
codesign --verify --deep --strict "$installed"
python - "$installed/Contents/MacOS" "$version" <<'PY'
from pathlib import Path
from subprocess import check_output
import sys

directory = Path(sys.argv[1])
for executable, flag, expected in (
    ("opentheremin-bridge", "--version", f"opentheremin-bridge {sys.argv[2]}"),
    ("opentheremin-bridge-gui", "--smoke-window", "OpenTheremin Bridge GUI ready"),
):
    output = check_output([directory / executable, flag], text=True, timeout=20)
    if output.strip() != expected:
        raise SystemExit(f"Unexpected {executable} output: {output}")
PY

(cd "$output" && shasum -a 256 "$name" > "$name.sha256")
printf 'Finder app copy and launch smoke passed: %s\n' "$output/$name"
