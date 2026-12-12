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

The release workflow builds a desktop app and command-line tool for each
target. Use the portable archive or install the desktop app with the native
package. Both use the operating system's MIDI and serial services and run
without installing Rust, Cargo, or Java.

| Platform | Portable | Installer | MIDI destination |
| --- | --- | --- | --- |
| Windows x64 | ZIP | Setup EXE | WinMM, for example [loopMIDI](https://www.tobias-erichsen.de/software/loopmidi.html) |
| macOS Apple Silicon | tar.gz | DMG with a Finder app | CoreMIDI, for example an IAC bus |
| Linux x86-64 | tar.gz | DEB | ALSA Sequencer |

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

## Desktop quick start

1. Start or enable your platform's MIDI destination and connect the Theremin.
   Close any app that already owns the Theremin's serial port.
2. Open **OpenTheremin Bridge** from the installed app menu, or run
   `opentheremin-bridge-gui` from the extracted archive (with `.exe` on Windows).
   Select the serial input and the MIDI destination. Use **Refresh ports** to
   pick up a newly connected device.
3. Select **Start bridge**. The desktop app runs at 31,250 baud and shows the
   number of forwarded messages. In your MIDI receiver, select the destination
   as its input. Select **Stop bridge** to release the serial port.

To inspect traffic, choose **Monitor → Decoded** for MIDI message names,
channels and values, or **Hex** for incoming serial bytes, then start the
bridge. The view keeps the most recent lines. Monitor defaults to **Off**.
Stop the bridge before switching modes.

Bridge v0.1.0 shipped the command-line tool. Use a newer release or the
[CI candidate packages](https://github.com/fantuz/OpenTheremin-Bridge/actions/workflows/release.yml)
for the desktop app. [Platform setup and system requirements](docs/releasing.md)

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

`cargo build --locked --release --features gui` builds both executables for
your host. The desktop executable is `target/release/opentheremin-bridge-gui`
(with `.exe` on Windows).

## Design and roadmap

- Parser, reconnect and latency design [Architecture](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/architecture.md)
- Paired firmware profiles and release provenance [Firmware compatibility](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/firmware-compatibility.md)
- Native Windows 11 endpoint roadmap [Windows MIDI Services](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/windows-midi-services.md)
- Static CRT, dependency inspection and clean-machine tests [Windows packaging](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/windows-packaging.md)
- Contribution and review requirements [Contributing](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/CONTRIBUTING.md)

## Licence

OpenTheremin Bridge is available under the [MIT licence](LICENSE). Third-party
Rust crates keep their respective licences.
