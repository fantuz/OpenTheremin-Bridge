# OpenTheremin Bridge

> **Alpha software.** The command line interface and configuration format can
> still change. Keep a known-good firmware image and test the bridge with a MIDI
> monitor before using it in a performance.

OpenTheremin Bridge turns the raw MIDI 1.0 byte stream produced by an
OpenTheremin V4 USB serial port into messages on a native MIDI output. It is a
clean-room replacement for the old Processing/Java serial converter: no Java
runtime is required, and the parser is designed for real MIDI framing rather
than fixed groups of three bytes.

## Downloads

The release workflow builds standalone executables for these targets.
You can run them from the extracted archives without installing Rust, Cargo or
Java. Each build uses the operating system's MIDI and serial services.

| Archive | Target and host requirements |
| --- | --- |
| Windows x64 ZIP | Includes the desktop GUI and a command-line executable in builds with GUI support. Both link the MSVC runtime statically. Use an existing WinMM destination such as [loopMIDI](https://www.tobias-erichsen.de/software/loopmidi.html). |
| macOS arm64 tar.gz | Apple Silicon. The deployment target is macOS 14.0 and the packaging runner is macOS 26. Use an existing CoreMIDI destination such as an IAC bus. |
| Linux x86-64 tar.gz | Ubuntu 22.04 is the build and runtime baseline. The executable uses glibc, ALSA and libudev. Use an existing ALSA Sequencer destination. |

Check [GitHub Releases](https://github.com/fantuz/OpenTheremin-Bridge/releases)
for published archives, and the
[Release packages workflow](https://github.com/fantuz/OpenTheremin-Bridge/actions/workflows/release.yml)
for CI candidates. The [release guide](docs/releasing.md) explains how to verify
downloads and configure MIDI routing on each platform. Windows has been
exercised on a real V4 through CH340 and loopMIDI. Each published version and
target has its own portability and hardware test record.

## Current compatibility

The bridge is being developed with the controller firmware in
[`fantuznet/OpenTheremin_V4_with_MIDI`](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI).
The exact profile contract, legacy-converter limits and release-pairing rules
are recorded in the [firmware compatibility guide](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/firmware-compatibility.md).
Its shared-transport build uses:

```text
31,250 baud, 8 data bits, no parity, 1 stop bit
```

The same ATmega328P transmit stream reaches the board's USB-serial adapter and
an optional physical MIDI OUT. A USB-only firmware can use another baud rate,
but the bridge and firmware must always agree exactly.

Fresh controller settings default to channel-2 messages such as:

```text
B1 07 vv    volume-loop CC7
B1 12 vv    pitch-rod CC18
B1 7B 00    All Notes Off
B1 78 00    All Sound Off
```

A valid settings record in the Theremin EEPROM can change the channel and
controller assignments. The bridge is intentionally one-way and cannot query
that configuration, so these bytes are defaults rather than parser invariants.

## Windows quick start

### Desktop app

1. Start loopMIDI and create a port such as `Theremin OUT`. Connect the
   Theremin and close any app that already has its COM port open.
2. Open `opentheremin-bridge-gui.exe` from the extracted Windows archive. Select
   the Theremin's COM port and the MIDI destination. Use **Refresh ports** if
   either device was added after opening the app.
3. Select **Start bridge**. The desktop app runs at 31,250 baud and shows the
   number of forwarded messages. In MIDI-OX or rekordbox, select the same
   loopMIDI port as the MIDI input. Select **Stop bridge** before opening the
   COM port in another app.

The GUI runs from a single executable and uses the existing Windows serial
driver and MIDI destination. Bridge v0.1.0 shipped the command-line tool.
Download a newer Windows GUI build from Releases or the CI candidates above.

### Command line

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

Serial-to-MIDI is deliberately the only enabled direction in the initial
release. This prevents an accidental virtual-port feedback loop and matches the
OpenTheremin controller use case.

## Platform model

The CH340 USB connection presents a serial device on every operating system.
The bridge sends its bytes to an existing native MIDI destination. On macOS
and Linux, set up your destination first, then run `./opentheremin-bridge list`
to find its exact name. The [release guide](docs/releasing.md) has examples.
A physical DIN output can go directly to a conventional USB-MIDI interface.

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

- **No MIDI output:** verify that the bridge owns the correct COM port, the baud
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

On Windows, `cargo build --locked --release --features windows-gui` builds
both standalone executables. The desktop executable is
`target/release/opentheremin-bridge-gui.exe`.

## Design and roadmap

- Parser, reconnect and latency design [Architecture](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/architecture.md)
- Paired firmware profiles and release provenance [Firmware compatibility](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/firmware-compatibility.md)
- Native Windows 11 endpoint roadmap [Windows MIDI Services](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/windows-midi-services.md)
- Static CRT, dependency inspection and clean-machine tests [Windows packaging](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/windows-packaging.md)
- Contribution and review requirements [Contributing](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/CONTRIBUTING.md)

## Licence

OpenTheremin Bridge is available under the [MIT licence](LICENSE). Third-party
Rust crates keep their respective licences.
