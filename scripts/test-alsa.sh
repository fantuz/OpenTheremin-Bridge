#!/usr/bin/env bash
# Test a real ALSA Sequencer subscription without a sound card or USB hardware.
set -euo pipefail
export LC_ALL=C

test_name=runtime::virtual_midi::virtual_source_survives_serial_reconnect
hosted=false
if [[ ${RUNNER_ENVIRONMENT:-} == github-hosted && ${GITHUB_ACTIONS:-} == true ]]; then
  hosted=true
  if [[ ! -c /dev/snd/seq ]] && sudo -n modprobe snd-seq; then
    sudo -n udevadm settle --timeout=5 || true
  fi
fi

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
if [[ -c /dev/snd/seq && -r /dev/snd/seq && -w /dev/snd/seq ]]; then
  echo 'Testing the host ALSA Sequencer'
  timeout 180 cargo test --locked --all-features --lib -- --ignored --exact "$test_name" |
    tee "$work/test.log"
else
  if [[ $hosted != true || $(uname -m) != x86_64 ]]; then
    echo 'A readable and writable /dev/snd/seq is required for local testing.' >&2
    exit 1
  fi

  # Some Azure kernels omit snd-seq. Boot a distribution kernel with only the
  # test binary, its libraries and the required modules. No disk, network, KVM
  # privileges or host kernel installation is needed.
  echo 'Testing the ALSA Sequencer in an isolated Ubuntu guest'
  sudo -n apt-get install -y --no-install-recommends qemu-system-x86 busybox-static cpio kmod zstd
  binary=$(cargo test --locked --all-features --lib --no-run --message-format=json |
    jq -ser 'map(select(.reason == "compiler-artifact" and .target.name == "opentheremin_bridge"
      and .profile.test and .executable != null))
      | if length == 1 then .[0].executable else error("Expected one Bridge test executable") end')
  [[ -x $binary ]] || { echo "Missing test executable: $binary" >&2; exit 1; }
  cd "$work"
  abi=$(apt-cache depends linux-image-generic |
    awk '$1 == "Depends:" && $2 ~ /^linux-image-[0-9].*-generic$/ {sub(/^linux-image-/, "", $2); print $2}')
  [[ $abi =~ ^[0-9.]+-[0-9]+-generic$ ]]
  apt-get download "linux-image-$abi" "linux-modules-$abi" "linux-modules-extra-$abi"
  for package in ./*.deb; do dpkg-deb -x "$package" kernel; done
  if [[ ! -d kernel/lib/modules ]]; then
    ln -s usr/lib kernel/lib
  elif [[ ! -d kernel/usr/lib/modules ]]; then
    mkdir -p kernel/usr/lib
    ln -s ../../lib/modules kernel/usr/lib/modules
  fi
  depmod -b "$work/kernel" "$abi"
  mkdir -p root/{bin,dev,proc,sys,tmp,usr/share} empty
  modprobe -C "$work/empty" -d "$work/kernel" -S "$abi" --show-depends snd-seq >modules
  cp "$(command -v busybox)" root/bin/busybox
  cp -a /usr/share/alsa root/usr/share/
  cp "$binary" root/bridge-test
  strip --strip-debug root/bridge-test
  ldd "$binary" | awk '{for (i=1; i<=NF; i++) if (substr($i,1,1)=="/") print $i}' |
    xargs -r cp -L --parents -t root

  cat >root/init <<'INIT'
#!/bin/busybox sh
set -eu
/bin/busybox mount -t devtmpfs devtmpfs /dev
exec </dev/console >/dev/console 2>&1
/bin/busybox mount -t proc proc /proc
/bin/busybox mount -t sysfs sysfs /sys
INIT
  while read -r action path _; do
    [[ $action == insmod ]] || continue
    module=$(basename "${path%.zst}")
    case $path in
      *.ko.zst) zstd -dc "$path" >"root/$module" ;;
      *.ko) cp "$path" "root/$module" ;;
      *) echo "Unexpected kernel module $path" >&2; exit 1 ;;
    esac
    printf '/bin/busybox insmod /%s\n' "$module" >>root/init
  done <modules
  printf '/bridge-test --ignored --exact %s\n/bin/busybox reboot -f\n' "$test_name" >>root/init
  chmod 755 root/init
  (cd root && find . -print0 | cpio --null --quiet -o -H newc) >initramfs
  timeout -k 5 150 qemu-system-x86_64 -accel tcg -cpu max -m 768 -no-reboot \
    -nodefaults -display none -serial stdio -nic none -kernel "kernel/boot/vmlinuz-$abi" \
    -initrd initramfs -append 'console=ttyS0 quiet panic=-1' | tee test.log
fi

# Neither a clean VM exit nor a stale filter that selects zero tests is a pass.
grep -Fq 'test result: ok. 1 passed; 0 failed;' "$work/test.log"
