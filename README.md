# OpenTheremin Bridge

<p align="center">
  <a href="https://github.com/fantuz/OpenTheremin-Bridge/actions/workflows/ci.yml"><img src="https://github.com/fantuz/OpenTheremin-Bridge/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI on main"></a>
  <a href="https://github.com/fantuz/OpenTheremin-Bridge/actions/workflows/release.yml"><img src="https://img.shields.io/badge/release%20builds-view%20runs-507269" alt="Release build runs"></a>
  <a href="https://github.com/fantuz/OpenTheremin-Bridge/releases/latest"><img src="https://img.shields.io/github/v/release/fantuz/OpenTheremin-Bridge?label=release" alt="Latest stable release"></a>
  <a href="https://github.com/fantuz/OpenTheremin-Bridge/releases"><img src="https://img.shields.io/github/downloads/fantuz/OpenTheremin-Bridge/total?label=downloads" alt="Release downloads"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/fantuz/OpenTheremin-Bridge" alt="MIT licence"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/Rust-1.85%2B-964b00?logo=rust" alt="Rust 1.85 or newer"></a>
  <a href="https://github.com/fantuz/OpenTheremin-Bridge/issues"><img src="https://img.shields.io/github/issues/fantuz/OpenTheremin-Bridge" alt="Open issues"></a>
</p>

OpenTheremin Bridge forwards MIDI from an OpenTheremin V4 over USB serial to a
native MIDI output. The desktop app lets you select ports, start and stop
forwarding, and watch message counts. The CLI offers the same forwarding engine
for terminal use and troubleshooting.

[Arduino controller firmware](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI) · [Firmware v2.2.0 and flash instructions](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI/releases/tag/v2.2.0)

## Downloads

**v0.3.0** · [Latest stable release](https://github.com/fantuz/OpenTheremin-Bridge/releases/latest) · [Release history](https://github.com/fantuz/OpenTheremin-Bridge/releases)

| Platform | Installer | Portable archive | MIDI destination |
| --- | --- | --- | --- |
| Windows 11 x64 | [Setup EXE](https://github.com/fantuz/OpenTheremin-Bridge/releases/download/v0.3.0/opentheremin-bridge-v0.3.0-x86_64-pc-windows-msvc-setup.exe) | [ZIP](https://github.com/fantuz/OpenTheremin-Bridge/releases/download/v0.3.0/opentheremin-bridge-v0.3.0-x86_64-pc-windows-msvc.zip) | WinMM, for example [loopMIDI](https://www.tobias-erichsen.de/software/loopmidi.html) |
| macOS Apple Silicon | [DMG](https://github.com/fantuz/OpenTheremin-Bridge/releases/download/v0.3.0/opentheremin-bridge-v0.3.0-aarch64-apple-darwin.dmg) | [tar.gz](https://github.com/fantuz/OpenTheremin-Bridge/releases/download/v0.3.0/opentheremin-bridge-v0.3.0-aarch64-apple-darwin.tar.gz) | Built-in virtual port or CoreMIDI destination |
| macOS Intel | [DMG](https://github.com/fantuz/OpenTheremin-Bridge/releases/download/v0.3.0/opentheremin-bridge-v0.3.0-x86_64-apple-darwin.dmg) | [tar.gz](https://github.com/fantuz/OpenTheremin-Bridge/releases/download/v0.3.0/opentheremin-bridge-v0.3.0-x86_64-apple-darwin.tar.gz) | Built-in virtual port or CoreMIDI destination |
| Linux x86-64 | [DEB](https://github.com/fantuz/OpenTheremin-Bridge/releases/download/v0.3.0/opentheremin-bridge_0.3.0_amd64.deb) | [tar.gz](https://github.com/fantuz/OpenTheremin-Bridge/releases/download/v0.3.0/opentheremin-bridge-v0.3.0-x86_64-unknown-linux-gnu.tar.gz) | Built-in virtual port or ALSA destination |

Every package includes the GUI and CLI. The Bridge uses the operating system’s
serial and MIDI services and runs without a separate Rust, Cargo, or Java
installation. The macOS deployment target is 14.0 and the Linux baseline is
Ubuntu 22.04. The Windows packages are unsigned. The macOS app has an ad-hoc
signature and ships without Apple notarization.

[SHA256SUMS for v0.3.0](https://github.com/fantuz/OpenTheremin-Bridge/releases/download/v0.3.0/SHA256SUMS) · [Install and verify](docs/releasing.md)

## Desktop quick start

**Windows 11 preview** — An optional [Windows MIDI Services build](docs/windows-midi-services.md)
creates **OpenTheremin MIDI** using a temporary Windows loopback pair.
Choose it as an **input** in your receiving app. The instructions below
apply to the stable downloads.

1. Connect the Theremin and close any app that owns its serial port.
   On Windows, start loopMIDI and create a port such as `Theremin OUT`.
2. Open **OpenTheremin Bridge** from the installed app menu, or run
   `opentheremin-bridge-gui` from the extracted archive (with `.exe` on Windows).
   Select your serial device. On macOS choose the `/dev/cu.` entry.
3. On **macOS or Linux**, choose **Create virtual port — OpenTheremin MIDI**.
   Bridge selects it automatically when a successful scan finds no destinations.
   You can also choose an existing IAC bus or ALSA destination. On **Windows**,
   select your loopMIDI port or another existing MIDI output.
4. Select **Start bridge**. In the receiving app, select **OpenTheremin MIDI**
   as its input, or use the existing port you selected. If the app scans only
   at startup, open it after starting Bridge. The desktop app uses 31,250 baud.

The virtual port is available while Bridge is running. A USB reconnect keeps
the same port and subscriptions. **Stop bridge** releases the port. You may
need to reselect it in the receiving app after restarting. The sent count
measures messages accepted by the MIDI service. Check reception in your app.

To inspect traffic, choose **Monitor → Decoded** for MIDI message names,
channels and values, or **Hex** for incoming serial bytes, then start the
bridge. The monitor defaults to **Off** and keeps the latest 120 lines.
Stop the bridge before switching modes. Use a MIDI receiver such as MIDI-OX
to confirm that messages reach the chosen destination.

When you stop Bridge or a connection fails, Bridge tries to release outstanding
notes and held sustain on the original MIDI output. The receiver must still be
reachable. Reconnecting starts a fresh session. If you use only CC7 and CC18,
Bridge sends no extra messages on stop.

## macOS and Linux command-line quick start

Run these from the extracted archive. Automatic selection needs one recognized
Theremin serial adapter. Use `--serial` with a path from `list` if needed.

```sh
./opentheremin-bridge list
./opentheremin-bridge run --virtual-midi --monitor decoded
```

For a custom source name use `--virtual-midi "Stage Left"`. To send to an
existing destination use `--midi-out "Destination name"` instead. Existing
scripts that omit both options still look for `Theremin OUT`. A virtual source
appears in the receiving app's **inputs** after startup. Bridge's `list` shows
existing **destinations**.

## Windows command-line quick start

1. Install and start loopMIDI, then create a port named `Theremin OUT`.
2. Close Arduino Serial Monitor and the old Java converter. Only one program can
   own the Theremin COM port.
3. Connect the Theremin and identify its COM port:

   ```powershell
   .\opentheremin-bridge.exe list
   ```

   `list` shows the names to pass to `--serial` and `--midi-out`. Skip it if
   you already know both names. It reports the serial devices first. If the
   MIDI backend takes more than three seconds, `list` reports the timeout and
   exits successfully with the serial results. Use the next steps to check
   whether MIDI data is actually flowing.

4. Start the one-way bridge:

   ```powershell
   .\opentheremin-bridge.exe run --serial COM11 --baud 31250 --midi-out "Theremin OUT" --monitor decoded
   ```

   `decoded` monitoring is for diagnosis. Once the route is proven, use
   `--monitor off` (the default) for normal performance.

5. Select `Theremin OUT` as the input in MIDI-OX or rekordbox. Move a hand near
   an antenna and confirm that only the data values change while the expected
   status/controller bytes remain stable.

The bridge forwards in one direction, from the serial input to the selected
MIDI output.

## Firmware compatibility

Use the [OpenTheremin V4 controller firmware v2.2.0](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI/releases/tag/v2.2.0).
The desktop app expects **31,250 baud, 8 data bits, no parity, and 1 stop bit**.
The default muted controller build supports three-byte MIDI compatibility.
The firmware and Bridge must use the same baud rate. [Controller firmware verification](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI/pull/11) · [Firmware and Bridge compatibility](docs/firmware-compatibility.md)

Fresh controller settings send the following channel 2 messages. A valid
saved configuration can change the MIDI channel and controller assignments.

```text
B1 07 vv    volume-loop CC7
B1 12 vv    pitch-rod CC18
B1 7B 00    All Notes Off
B1 78 00    All Sound Off
```

## Verification

- For **v0.3.0**, CI builds and smoke-tests packages on all four targets,
  tests the Linux DEB install and purge, and compares uploaded GitHub release
  assets with the build checksums. [v0.3.0 release](https://github.com/fantuz/OpenTheremin-Bridge/releases/tag/v0.3.0)
- On **Windows**, live forwarding through loopMIDI to MIDI-OX passed in Decoded,
  Hex, and Off on v0.2.0-rc.2. The final v0.2.0 installer passed installation,
  GUI launch, and uninstall in Windows 11 Sandbox without the Visual C++
  Redistributable. [RC2 live test](https://github.com/fantuz/OpenTheremin-Bridge/pull/16#issuecomment-7656151258) · [v0.2.0 notes](https://github.com/fantuz/OpenTheremin-Bridge/releases/tag/v0.2.0)
- On **macOS and Linux**, the native MIDI test uses a separate receiver and
  simulated serial input. [Live Theremin tests](https://github.com/fantuz/OpenTheremin-Bridge/issues/13)
  still require physical hardware.

## Why a full MIDI parser matters

The bridge understands channel-message lengths, running status, System Common,
realtime bytes interleaved with another message, and bounded SysEx. This avoids
turning a damaged or misconfigured serial stream into plausible-looking `F2`
or `F6` messages. It also leaves a path to support normal two-byte Channel
Pressure when the firmware no longer needs three-byte-only compatibility.

Malformed, truncated and oversized input is counted and resynchronised rather
than silently forwarded. Parser storage is bounded. Per-message monitoring is
opt-in and intentionally verbose, so leave it off for normal low-latency use.

## Troubleshooting

- **Two Mac serial paths for one Theremin**. If an older build lists
  `/dev/cu.usbserial-1420` and `/dev/tty.usbserial-1420`, select the
  `/dev/cu.` path. The suffix varies by device and USB port.
- **No MIDI destinations on macOS or Linux**. Choose **Create virtual port**
  or run with `--virtual-midi`. If the MIDI service fails to start, check
  Audio MIDI Setup on macOS or access to `/dev/snd/seq` on Linux.
- **Using an existing IAC bus on macOS**.
  In **Audio MIDI Setup → Window → Show MIDI Studio**, double-click **IAC Driver**.
  Check **Device is online**, add a bus if needed, and click **Apply**.
  In Bridge, select **Refresh ports** and choose the bus as output. Select
  the same bus as input in your receiving app. [Mac setup and diagnostics](docs/releasing.md#macos-apple-silicon-and-intel)
- **No MIDI output on Windows**. Verify that the bridge owns the correct COM port, the baud
  is 31,250, and the MIDI output name is the loopMIDI port that the receiver has
  opened.
- **`F2`, `F6`, random Program Changes:** stop the bridge and verify the firmware
  and selected baud. Those messages are not normal output from the controller
  profile.
- **Access denied on COM port:** close Arduino IDE's Serial Monitor, upload
  tools, and every other serial bridge.
- **Bridge reconnects after starting:** opening an Arduino-style serial port can
  reset the board through DTR. During the startup grace period the bridge drains
  and counts boot/stale bytes instead of replaying them as a burst.
- **The front LEDs go dark when the bridge opens COM:** stop the bridge and
  power-cycle the controller. The default `--dtr assert` matches the usual
  Arduino/Processing serial behavior. If a particular USB-serial board behaves
  differently, compare `--dtr preserve` and `--dtr deassert`; the connection
  banner prints the chosen policy. Do not repeatedly toggle DTR during a test.
- **MIDI is visible but rekordbox is silent:** first prove the same port in
  MIDI-OX, then configure rekordbox MIDI Learn. DAW configuration is downstream
  of this bridge.
- **A packaged build reports `VCRUNTIME140.dll` or `MSVCP140.dll` missing:** the
  official portable Windows x64 artifact was packaged incorrectly. Record its
  SHA-256 and open an issue. A locally built dynamically linked executable can
  instead use the latest Microsoft Visual C++ v14 Redistributable for x64.

## Build and verify

Install a current stable Rust toolchain, then run:

```powershell
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets --all-features
cargo build --locked --release --all-features
./scripts/verify-windows-static-crt.ps1 -Binary target/release/opentheremin-bridge.exe
./scripts/verify-windows-static-crt.ps1 -Binary target/release/opentheremin-bridge-gui.exe
./scripts/smoke-windows-release.ps1 -Binary target/release/opentheremin-bridge.exe -ChecksumFile target/release/opentheremin-bridge.exe.sha256
```

The executables are written to `target/release/`. CI repeats formatting,
linting and tests and builds on Windows, macOS and Ubuntu. The last three
commands are Windows-only. They reject Visual C++ Redistributable imports
from both executables, exercise the CLI under a minimal `PATH`, and write its
SHA-256 file. The release workflow also checks the executables extracted from
each archive and uploads the packages for review. See
[testing](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/testing.md)
for the hardware smoke procedure.

`cargo build --locked --release --features gui` builds both executables for
your host. The desktop executable is `target/release/opentheremin-bridge-gui`
(with `.exe` on Windows).

## Design and roadmap

- Parser, reconnect and latency design [Architecture](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/architecture.md)
- Paired firmware profiles and release provenance [Firmware compatibility](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/firmware-compatibility.md)
- [Windows 11 virtual MIDI preview and compatibility checks](docs/windows-midi-services.md)
- Static CRT, dependency inspection and clean-machine tests [Windows packaging](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/windows-packaging.md)
- Contribution and review requirements [Contributing](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/CONTRIBUTING.md)

## Licence

OpenTheremin Bridge is available under the [MIT licence](LICENSE). Third-party
Rust crates keep their respective licences.
