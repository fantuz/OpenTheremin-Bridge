#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C

fail() {
  printf 'Release dependency check failed: %s\n' "$*" >&2
  exit 1
}

[[ $# -eq 2 || ( $# -eq 3 && $3 == --gui ) ]] ||
  fail "usage: $0 <target-triple> <extracted-binary> [--gui]"
target=$1
binary=$2
mode=${3:-}
[[ -f "$binary" && -x "$binary" ]] || fail "expected an executable at $binary"
# Pass an absolute path so file names beginning with a dash cannot become options.
binary="$(cd "$(dirname -- "$binary")" && pwd)/$(basename -- "$binary")"

verify_macos() {
  [[ $(uname -s) == Darwin ]] || fail "the macOS binary must be inspected on macOS"
  local arch commands min_os imports library
  arch=$(lipo -archs "$binary")
  [[ "$arch" == "$1" ]] || fail "expected a single $1 slice, got $arch"
  codesign --verify --strict "$binary"

  commands=$(otool -l "$binary")
  min_os=$(awk '
    $1 == "cmd" { build = ($2 == "LC_BUILD_VERSION") }
    build && $1 == "minos" { print $2 }
  ' <<< "$commands")
  [[ "$min_os" == 14.0 || "$min_os" == 14.0.0 ]] ||
    fail "expected the macOS 14.0 deployment target, got ${min_os:-no build version}"
  [[ "$commands" != *LC_RPATH* ]] || fail "unexpected Mach-O runtime search path"

  imports=$(otool -L "$binary")
  printf '%s\n' "$imports"
  imports=$(awk 'NR > 1 && NF { print $1 }' <<< "$imports")
  [[ -n "$imports" ]] || fail "no Mach-O dependencies were parsed"
  [[ "$imports" == */CoreMIDI.framework/* ]] || fail "CoreMIDI was not linked"
  while IFS= read -r library; do
    case "$library" in
      /System/Library/*|/usr/lib/*) ;;
      *) fail "Mach-O dependency is outside Apple's system library paths: $library" ;;
    esac
  done <<< "$imports"

  printf 'Verified %s Mach-O with macOS %s deployment target.\n' "$arch" "$min_os"
}

verify_linux() {
  [[ $(uname -s) == Linux ]] || fail "the Linux binary must be inspected on Linux"
  local header dynamic imports library versions max_glibc dependencies
  header=$(readelf -W -h "$binary")
  [[ "$header" == *ELF64* && "$header" == *"Advanced Micro Devices X86-64"* ]] ||
    fail "expected a Linux x86-64 ELF executable"

  dynamic=$(readelf -W -d "$binary")
  [[ "$dynamic" != *"(RPATH)"* && "$dynamic" != *"(RUNPATH)"* ]] ||
    fail "unexpected ELF runtime search path"
  imports=$(sed -n 's/.*(NEEDED).*\[\([^]]*\)\].*/\1/p' <<< "$dynamic")
  [[ $'\n'"$imports"$'\n' == *$'\nlibasound.so.2\n'* &&
      $'\n'"$imports"$'\n' == *$'\nlibudev.so.1\n'* ]] ||
    fail "expected direct ALSA and libudev dependencies"
  while IFS= read -r library; do
    case "$library" in
      libasound.so.2|libudev.so.1|libc.so.6|libgcc_s.so.1|libm.so.6|libdl.so.2|libpthread.so.0|librt.so.1|ld-linux-x86-64.so.2) ;;
      libGL.so.1|libGLX.so.0|libEGL.so.1|libOpenGL.so.0|libX11.so.6|libX11-xcb.so.1|libxcb.so.1|libxkbcommon.so.0|libxkbcommon-x11.so.0|libwayland-client.so.0|libwayland-cursor.so.0|libwayland-egl.so.1|libXcursor.so.1|libXi.so.6|libXrandr.so.2)
        [[ "$mode" == --gui ]] || fail "unexpected CLI desktop dependency: $library"
        ;;
      *) fail "unexpected direct ELF dependency: $library" ;;
    esac
  done <<< "$imports"
  printf 'ELF direct dependencies\n%s\n' "$imports"

  versions=$(readelf -W --version-info "$binary")
  max_glibc=$(awk '
    {
      for (i = 1; i < NF; ++i) {
        if ($i == "Name:" && $(i+1) ~ /^GLIBC_[0-9]/) {
          version = $(i+1)
          sub(/^GLIBC_/, "", version)
          print version
        }
      }
    }
  ' <<< "$versions" | sort -V | tail -n 1)
  [[ -n "$max_glibc" ]] || fail "no glibc version requirements were parsed"
  [[ "$versions" != *GLIBC_PRIVATE* ]] || fail "private glibc ABI requirement detected"
  [[ $(printf '%s\n' "$max_glibc" 2.35 | sort -V | tail -n 1) == 2.35 ]] ||
    fail "GLIBC_$max_glibc exceeds the Ubuntu 22.04 ABI baseline GLIBC_2.35"

  dependencies=$(env -i PATH=/usr/bin:/bin LC_ALL=C ldd "$binary")
  # Strip ASLR addresses so the report describes linkage rather than the run.
  sed -E 's/[[:space:]]*\(0x[0-9a-f]+\)$//' <<< "$dependencies"
  [[ -n "$dependencies" && "$dependencies" != *"not found"* ]] ||
    fail "the host loader could not resolve every dependency"
  printf 'Verified x86-64 ELF with highest required glibc symbol version GLIBC_%s.\n' "$max_glibc"
}

case "$target" in
  aarch64-apple-darwin) verify_macos arm64 ;;
  x86_64-apple-darwin) verify_macos x86_64 ;;
  x86_64-unknown-linux-gnu) verify_linux ;;
  *) fail "unsupported target $target" ;;
esac
