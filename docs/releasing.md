# OpenTheremin Bridge releases

Each archive contains the command-line bridge executable, README, licence,
this guide, `BUILD-INFO.txt` and `DEPENDENCIES.txt`. Windows uses ZIP and
includes the desktop executable in builds with GUI support. macOS and Linux
use tar.gz to preserve the executable permission. The file name includes
the version and Rust target, for example
`opentheremin-bridge-v0.1.0-aarch64-apple-darwin.tar.gz`.

The executable needs no Rust, Cargo or Java installation. The serial driver
for the Theremin and a working native MIDI destination are prerequisites for
routing. The package metadata records the target, compatibility baseline
and dependencies. The initial Windows archive has no Authenticode signature.
The macOS executable has an ad-hoc signature and ships without Developer ID
signing or notarization. Security prompts may appear when opening a download.
Use the repository's official release and check its checksum before running it.

## Verify and start

Compare the SHA-256 of the downloaded archive with the `.sha256` file in
its CI artifact or the corresponding line in the release's `SHA256SUMS`.
Substitute your downloaded archive name in the command for your platform.

| Platform | Command |
| --- | --- |
| Windows (PowerShell) | `Get-FileHash -Algorithm SHA256 "archive.zip"` |
| macOS | `shasum -a 256 "archive.tar.gz"` |
| Linux | `sha256sum "archive.tar.gz"` |

Extract the archive, open a terminal in the extracted directory, and try
`--version`, `--help` and `list` with the executable. The `list` command
displays available serial ports and MIDI destinations. A headless environment
can still list serial ports and report that MIDI outputs are unavailable.
The `run` command requires the native MIDI backend and an accessible destination.
Close any serial monitor or other bridge that owns the USB serial port.

### Windows x64

The `x86_64-pc-windows-msvc` executables use the static MSVC runtime. CI checks
both PE dependency tables for Redistributable imports and launches the extracted
executables on Windows Server 2025. Windows 11 with no Visual C++ Redistributable
is the separate clean-host validation target.

Connect the Theremin, confirm Windows assigns a COM port, and start an existing
WinMM destination such as [loopMIDI](https://www.tobias-erichsen.de/software/loopmidi.html).
If no COM port appears, check the cable and the USB serial driver for your
adapter. Create a loopMIDI port such as `Theremin OUT`. Open
`opentheremin-bridge-gui.exe`, choose your serial port and MIDI output, then
select **Start bridge**. Use **Refresh ports** to pick up devices added after
launching. The desktop app uses 31,250 baud. When using the command line,
substitute the names shown by `list`.

```powershell
.\opentheremin-bridge.exe list
.\opentheremin-bridge.exe run --serial COM11 --baud 31250 --midi-out "Theremin OUT" --monitor decoded
```

Select that same loopMIDI port as the input in your receiving application.

### macOS Apple Silicon

The `aarch64-apple-darwin` binary declares a minimum deployment target of
macOS 14.0. CI checks the target architecture and system dependencies and
launches the archive on macOS 26. Launch and routing on macOS 14 need their
own checks.

In Audio MIDI Setup, show MIDI Studio. Open IAC Driver, bring the device
online, and add a bus. Select the bus as an input in your receiving application.
The bridge sees the bus as a CoreMIDI destination. For Apple’s setup instructions,
see [Transfer MIDI information between apps](https://support.apple.com/guide/audio-midi-setup/transfer-midi-information-between-apps-ams1013/mac).

```sh
./opentheremin-bridge list
./opentheremin-bridge run --serial /dev/cu.usbserial-1234 --baud 31250 --midi-out "IAC Driver Theremin" --monitor decoded
```

Use the serial device and destination name printed on your Mac. If the device
is missing, check that the USB data connection and the adapter's driver work.

### Linux x86-64

The `x86_64-unknown-linux-gnu` binary is built and launched on Ubuntu 22.04
and CI checks its glibc symbol requirements against the 2.35 baseline. The
archive expects the system dynamic loader and libraries. On Ubuntu 22.04
install the runtime packages if they are missing.

```sh
sudo apt install libasound2 libudev1
```

Open a receiving ALSA Sequencer app or MIDI destination before starting the
bridge. The system must provide ALSA Sequencer access, normally through
`/dev/snd/seq`. If the serial port reports permission denied, check its device
permissions. On Ubuntu the device is often assigned to `dialout` and a group
change takes effect after signing out and back in. Use the bridge as your
normal user.

```sh
./opentheremin-bridge list
./opentheremin-bridge run --serial /dev/ttyUSB0 --baud 31250 --midi-out "Your ALSA destination" --monitor decoded
```

Substitute your own port and destination names. To inspect Sequencer ports
separately, use `aconnect -o` from the optional `alsa-utils` package.

## Build candidates and publish

1. Match the version in `Cargo.toml` and `Cargo.lock`. Run the
   [Release packages workflow](https://github.com/fantuz/OpenTheremin-Bridge/actions/workflows/release.yml)
   from a pull request or manually to generate review artifacts with locked
   dependencies and the three target toolchains.
2. For a release, use a `v<version>` tag that matches the Cargo package version
   exactly, including a SemVer prerelease suffix if present. Pushing the tag
   builds the three archives and stages them in a GitHub draft with
   `SHA256SUMS`. Review the draft and its checksums before publication.
3. Record clean-host launch evidence and a real 31,250-baud serial-to-MIDI
   run for each platform and archive hash before describing that build as
   stable. List any unverified platform or OS version in the release notes.
   See the [hardware test](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/testing.md)
   and [clean-Windows procedure](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/windows-packaging.md).

CI inspects dependencies and runs `--version`, `--help`, and `list` on the
command-line executable in each extracted package. The Windows package also
checks the GUI version, opens and closes its window, and records the executable
hash in `BUILD-INFO.txt`. Test desktop interactions, real serial input, MIDI
routing and clean desktop installation separately. Build metadata records the
tagged commit and toolchain. The locked dependency graph makes the build
repeatable, while different runner images or toolchain versions can produce
different hashes.
