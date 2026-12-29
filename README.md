# OpenTheremin Bridge

<!-- project-badges:start -->
<p align="center">
  <a href="https://github.com/fantuz/OpenTheremin-Bridge/actions/workflows/firmware-contract.yml"><img src="https://github.com/fantuz/OpenTheremin-Bridge/actions/workflows/firmware-contract.yml/badge.svg?branch=main" alt="Firmware UART contract on main" height="20"></a>
  <a href="https://github.com/fantuz/OpenTheremin-Bridge/actions/workflows/ci.yml"><img src="https://github.com/fantuz/OpenTheremin-Bridge/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI on main" height="20"></a>
  <a href="https://github.com/fantuz/OpenTheremin-Bridge/actions/workflows/release.yml"><img src="https://img.shields.io/badge/release%20builds-view%20runs-507269" alt="Release build runs" height="20"></a>
  <br>
  <a href="https://github.com/fantuz/OpenTheremin-Bridge/releases/latest"><img src="https://img.shields.io/github/v/release/fantuz/OpenTheremin-Bridge?label=release" alt="Latest stable release" height="20"></a>
  <a href="https://github.com/fantuz/OpenTheremin-Bridge/releases"><img src="https://img.shields.io/github/downloads/fantuz/OpenTheremin-Bridge/total?label=downloads" alt="Release downloads" height="20"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/Rust-1.85%2B-964b00?logo=rust" alt="Rust 1.85 or newer" height="20"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/fantuz/OpenTheremin-Bridge" alt="MIT licence" height="20"></a>
  <a href="https://github.com/fantuz/OpenTheremin-Bridge/issues"><img src="https://img.shields.io/github/issues/fantuz/OpenTheremin-Bridge" alt="Open issues" height="20"></a>
</p>
<!-- project-badges:end -->

OpenTheremin Bridge forwards MIDI from an OpenTheremin V4 over USB serial to a
native MIDI output. The desktop app lets you select ports, start and stop
forwarding, and watch message counts. The CLI offers the same forwarding engine
for terminal use and troubleshooting.

<p align="center">
  <a href="https://fantuz.github.io/OpenTheremin-Bridge/"><img src="docs/images/companion.png" alt="OpenTheremin Bridge browser companion playing G4 at 392 Hz, with a pitch pad, waveform and piano keys" width="900"></a>
  <br>
  <sub><a href="https://fantuz.github.io/OpenTheremin-Bridge/">Play the phone theremin</a> · G4 on the browser pad at 392 Hz · <a href="#phone-theremin">Pair a phone and desktop</a></sub>
</p>

[V4 web controller and USB monitor](https://fantuznet.github.io/OpenTheremin_V4_with_MIDI/) · [Arduino controller firmware](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI) · [Firmware v2.3.1 and flash instructions](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI/releases/tag/v2.3.1)

## Downloads

**v0.5.2** · [Latest stable release](https://github.com/fantuz/OpenTheremin-Bridge/releases/latest) · [Release history](https://github.com/fantuz/OpenTheremin-Bridge/releases)

| Platform | Installer | Portable archive | MIDI destination |
| --- | --- | --- | --- |
| Windows 11 x64 | [Setup EXE](https://github.com/fantuz/OpenTheremin-Bridge/releases/download/v0.5.2/opentheremin-bridge-v0.5.2-x86_64-pc-windows-msvc-setup.exe) | [ZIP](https://github.com/fantuz/OpenTheremin-Bridge/releases/download/v0.5.2/opentheremin-bridge-v0.5.2-x86_64-pc-windows-msvc.zip) | [loopMIDI or built-in Windows MIDI](#choose-a-windows-midi-route) |
| macOS Apple Silicon | [DMG](https://github.com/fantuz/OpenTheremin-Bridge/releases/download/v0.5.2/opentheremin-bridge-v0.5.2-aarch64-apple-darwin.dmg) | [tar.gz](https://github.com/fantuz/OpenTheremin-Bridge/releases/download/v0.5.2/opentheremin-bridge-v0.5.2-aarch64-apple-darwin.tar.gz) | Built-in virtual port or CoreMIDI destination |
| macOS Intel | [DMG](https://github.com/fantuz/OpenTheremin-Bridge/releases/download/v0.5.2/opentheremin-bridge-v0.5.2-x86_64-apple-darwin.dmg) | [tar.gz](https://github.com/fantuz/OpenTheremin-Bridge/releases/download/v0.5.2/opentheremin-bridge-v0.5.2-x86_64-apple-darwin.tar.gz) | Built-in virtual port or CoreMIDI destination |
| Linux x86-64 | [DEB](https://github.com/fantuz/OpenTheremin-Bridge/releases/download/v0.5.2/opentheremin-bridge_0.5.2_amd64.deb) | [tar.gz](https://github.com/fantuz/OpenTheremin-Bridge/releases/download/v0.5.2/opentheremin-bridge-v0.5.2-x86_64-unknown-linux-gnu.tar.gz) | Built-in virtual port or ALSA destination |

Every package includes the GUI, CLI and optional phone companion. The Bridge uses the operating system’s
serial and MIDI services and runs without a separate Rust, Cargo, or Java
installation. The macOS deployment target is 14.0 and the Linux baseline is
Ubuntu 22.04. The Windows packages are unsigned. The macOS app has an ad-hoc
signature and ships without Apple notarization.

[SHA256SUMS for v0.5.2](https://github.com/fantuz/OpenTheremin-Bridge/releases/download/v0.5.2/SHA256SUMS) · [Install and verify](docs/releasing.md)

## Phone theremin

Play with touch, keyboard or **Enable tilt**. Hold your phone steady, screen up.
Lower the right edge to raise pitch, and lift the top edge for more volume.
**Recenter** sets a new resting position. Motion needs permission and a
compatible phone browser on HTTPS. The pad and keys also work offline.

**Using a V4 in the browser.** Open **Hardware & MIDI** in a compatible
desktop browser such as Edge or Chrome. Close the desktop Bridge and serial
monitor before choosing **Connect USB serial**. Select the V4 at 31,250 baud
with the default channel 2 CC7 and CC18 assignments. The browser synthesizes
sound even when the firmware build mutes the board's audio. Select **Stop**
to release USB before returning to the desktop app. For optional Web MIDI,
choose **Enable MIDI** and an existing destination. Only enable the output
you intend to control. [V4 firmware and setup](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI#installation)

Bridge includes a [single-file companion](companion/phone-theremin.html).
Open that HTML file or use the [installed shortcut](docs/releasing.md#phone-companion).
The CLI command `opentheremin-bridge companion` writes a fresh copy in
the current folder. You can supply a different output filename. It refuses to
replace an existing file.

To play your computer from a phone, open **Wireless phone** on both devices on
the same Wi-Fi. Keep the temporary connection codes private.

1. On the desktop, choose **Receive here** and copy the invitation to your phone.
2. On the [phone page](https://fantuz.github.io/OpenTheremin-Bridge/), choose
   **Send from here**, paste the invitation and choose **Create reply**.
3. Paste the reply back on the desktop and select **Connect**. Return to the
   phone tab and play. Set the phone volume slider to zero for desktop audio only.
4. For MIDI, on the receiving page open **Hardware & MIDI → Enable MIDI** and
   choose an existing output such as loopMIDI. Map CC7 and CC18 on channel 2.
   **Stop** disconnects. A direct WebRTC connection may fail on isolated networks.

This browser-to-browser route sends pitch and level only. It works without
the USB serial process, uses the receiving browser's Web MIDI outputs and
cannot create a new native virtual port. There is no signalling server, audio
stream, camera or microphone. See [testing and limitations](docs/testing.md#phone-companion).

## Choose a Windows MIDI route

**Faster USB recovery in v0.5.1.** Select your numbered port in the GUI
or pass its full name, for example `--serial COM11`. If it disappears
after opening, Bridge checks for its return about every 500 ms during
longer retry waits for up to one minute. When the port returns, Bridge confirms
the name before opening it. `COM11` can no longer match `COM110`.
The default `auto` selector keeps the usual retry schedule.
[How reconnection works](https://github.com/fantuz/OpenTheremin-Bridge/blob/v0.5.1/docs/architecture.md#windows-usb-recovery)

**For a new setup on a supported Windows 11 PC, try the built-in port first.**
It saves you an extra app. Both controls resumed automatically in our
[live USB tests](#live-theremin-on-windows).
The built-in port also had lower median latency in a separate
[simulated routing test](#windows-midi-latency-and-delivery).

**Already using loopMIDI?** Keep it if you want your port to stay visible
between sessions, have working mappings or need compatibility with an
older Windows setup.

| If you want to… | Choose in Bridge under **MIDI output destination** | Choose as **input** in MIDI-OX or rekordbox |
| --- | --- | --- |
| [Keep loopMIDI](docs/windows-midi-services.md#use-loopmidi) | Your existing name, for example `loopMIDI Port` or `Theremin OUT` | The exact same name |
| [Have Bridge create the port](docs/windows-midi-services.md#use-the-built-in-windows-port) | **Create virtual port — OpenTheremin MIDI** | **OpenTheremin MIDI** after starting Bridge |

With **loopMIDI**, the port stays available while loopMIDI runs, even if
you stop Bridge. The **built-in route** creates and removes its own port.
It requires Windows 11 x64 25H2 or later, Windows MIDI Services in full mode
and the loopback transport. [Check availability](docs/windows-midi-services.md#check-windows-midi)
before downloading any optional Microsoft files. Existing loopMIDI users
can skip this check.

Both routes carry the same controller values. [Compare performance and stability](docs/windows-midi-services.md#performance-and-stability) · [Switch routes](docs/windows-midi-services.md#switch-routes-without-losing-your-setup)

## Desktop quick start

1. Connect the Theremin by USB. Close Arduino Serial Monitor and any other
   serial converter, including the old Java converter. If you use loopMIDI,
   start it and leave it running.
2. Launch **OpenTheremin Bridge** from your apps or run
   `opentheremin-bridge-gui` (`.exe` on Windows) from the extracted archive.
   Select the Theremin serial port. On macOS choose the `/dev/cu.` entry.
   The desktop app uses 31,250 baud.
3. On Windows, choose **one** route from the table above. For the built-in
   port, wait for **Windows MIDI ready**. On macOS or Linux, select
   **Create virtual port — OpenTheremin MIDI** or an existing destination.
4. Select **Start bridge** and wait for **Connected**. Then open or rescan
   the receiving app and choose the matching **input only**. Leave its
   matching output unselected to avoid feedback.

On Windows, **Windows MIDI ready** means the API is available. An input
can appear while Bridge is still connecting. If the sent count rises but
the receiver is silent, leave Bridge running, deselect that input, apply
the change and select it again. [Windows troubleshooting](docs/windows-midi-services.md#troubleshooting)

With the default controller settings, moving a hand near the volume loop
changes **CC7** and moving it near the pitch rod changes **CC18**, both on
channel 2. [Check each antenna and map two controls](docs/windows-midi-services.md#map-your-theremin).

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

**Reconnecting to an existing output in v0.5.2**. On first connection, the CLI
accepts an exact name or a unique partial match. Check the displayed name
before playing. If the port disappears, Bridge waits for that same, unique
name. For example, a run connected to `loopMIDI Port` will wait if only
`loopMIDI Port 1` is available. To change ports, restart with the new name.
The GUI already uses exact selections. Virtual sources keep their existing
reconnection behavior.

## Windows command-line quick start

In PowerShell, open the Bridge folder and run `.\opentheremin-bridge.exe list`.
Replace `COM11` with your serial port. Run **one** command at a time.

**Existing loopMIDI port** — Start loopMIDI first and substitute your port's
exact name from **MIDI outputs**.

```powershell
.\opentheremin-bridge.exe run --serial COM11 --baud 31250 --midi-out "loopMIDI Port" --monitor decoded
```

**Built-in Windows port** — Check that `list` reports **Virtual MIDI available**.
Bridge creates the input when you start forwarding.

```powershell
.\opentheremin-bridge.exe run --serial COM11 --baud 31250 --virtual-midi --monitor decoded
```

Use Ctrl+C to stop before switching routes. Without either output option,
the CLI looks for an existing `Theremin OUT` port. Omit `--monitor decoded`
for normal use. If MIDI discovery times out, `list` still prints serial
ports. [Troubleshoot the selected route](docs/windows-midi-services.md#troubleshooting).

## Two Theremins with separate Bridge processes

Each running Bridge currently handles one board. For two V4s, run `list`
and identify each serial port by connecting one board at a time. In loopMIDI,
create two ports named `V4 Left` and `V4 Right`. Run the first command in one
PowerShell window and the second in another. Substitute your actual COM ports.

```powershell
.\opentheremin-bridge.exe run --serial COM11 --baud 31250 --midi-out "V4 Left"
.\opentheremin-bridge.exe run --serial COM12 --baud 31250 --midi-out "V4 Right"
```

Select both inputs in the receiving app and map each separately. Keep the
destinations distinct when both boards use the default channel 2. Sharing
one destination requires a backend that accepts multiple clients, separate
MIDI channels and separate mappings. Otherwise, one board's controls or panic
messages can affect the other. Close any browser USB monitor first.

This workaround still needs a two-board hardware test. [Issue #10](https://github.com/fantuz/OpenTheremin-Bridge/issues/10)
tracks independent routes and reconnection within one process.

## Firmware compatibility

Use the [OpenTheremin V4 controller firmware v2.3.1](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI/releases/tag/v2.3.1).
The desktop app expects **31,250 baud, 8 data bits, no parity, and 1 stop bit**.
Choose **MIDI only** for a silent controller or **Audio + MIDI** for the V4’s onboard synthesizer.
Both v2.3.1 downloads use the same three-byte MIDI profile. Bridge v0.5.2 works
with either image at 31,250 baud. Audio stays on the V4’s jack.
[Audio setup and verification](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI/pull/14)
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

- For **v0.5.2**, CI tests the browser companion and MIDI forwarding, builds
  packages for all four targets and checks the bundled HTML against the CLI
  export. The release workflow verifies uploaded packages against the build
  checksums. [v0.5.2 release](https://github.com/fantuz/OpenTheremin-Bridge/releases/tag/v0.5.2)
- The [firmware comparison](.github/workflows/firmware-contract.yml) tests
  v2.3.0 and v2.3.1 MIDI-only and Audio + MIDI captures on Windows, macOS
  and Linux. It also checks firmware `main` against the v2.3.1 baseline.
  A separate Ubuntu job rebuilds both v2.4.0-rc.3 profiles and checks their
  HEX hashes and simulated MIDI streams. The [RC3 tests](tests/fixtures/README.md#firmware-v240-rc3)
  cover saved mappings and a disconnect during a partial message. The
  hardware results below identify the versions actually tested.
- The [v0.4.0 Windows MIDI host](https://github.com/fantuz/OpenTheremin-Bridge/issues/4#issuecomment-7678999151)
  passed 30 cycles of port creation, simulated serial reconnection and
  shutdown. An independent WinMM receiver matched all 750 expected
  messages. Windows MIDI Service stayed running throughout.
- Earlier [Windows loopMIDI tests](https://github.com/fantuz/OpenTheremin-Bridge/pull/16#issuecomment-7656151258)
  verified live forwarding in Decoded, Hex and Off with MIDI-OX.
- On **macOS and Linux**, the native MIDI test uses a separate receiver and
  simulated serial input. [Live Theremin tests](https://github.com/fantuz/OpenTheremin-Bridge/issues/13)
  still require physical hardware.

### Live Theremin on Windows

**Released v0.5.1 with [V4 v2.3.1 Audio + MIDI](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI/releases/tag/v2.3.1).**
On Windows 11 at 31,250 baud, MIDI-OX received channel 2 CC7 and CC18
through **OpenTheremin MIDI** before and after a USB disconnect. Bridge
reopened COM11 in **0.266 s** and both controls arrived **1.891 s** after
Windows listed the port again. The input stayed selected.

MIDI-OX matched all 8,711 messages during its listening window. Two other
Windows MIDI listeners each matched all 9,497 complete messages in order.
One incomplete message was counted only at shutdown. No partial data
reached the receivers. [Capture, timing and parser replay](docs/windows-midi-services.md#released-bridge-and-firmware)

**Earlier comparison with v0.5.0.** Both controls returned automatically after all four USB interruptions.
On one Windows 11 PC, the [PR #26 build](https://github.com/fantuz/OpenTheremin-Bridge/pull/26)
averaged **1.93 s** from COM11's stable return to the first MIDI message.
The published v0.5.0 build averaged **3.76 s**.

| Build tested on a physical V4 | First recovery | Second recovery | Complete messages per receiver |
| --- | ---: | ---: | ---: |
| PR #26, the code included in v0.5.1 | 1.828 s | 2.032 s | 39,023 |
| v0.5.0 portable release | 3.594 s | 3.922 s | 13,118 |

Two WinMM receivers stayed connected to **OpenTheremin MIDI** during each
run. Both matched every complete channel 2 CC7 (volume loop) and CC18
(pitch rod) message in the Bridge log, in order, at 31,250 baud. No one had
to reselect the input or restart Windows MIDI Service.

Opening COM11 sooner accounted for the difference. From open to first CC,
all four trials took 1.625 s, including the 1.5 s startup grace. The gaps
differed and each build had only two trials. Recovery depends on the retry
timing. These tests measured USB recovery on the PR build before final
packaging. Playing latency was outside their scope.

[Trial details and limits](https://github.com/fantuz/OpenTheremin-Bridge/blob/v0.5.1/docs/windows-midi-services.md#usb-recovery-comparison) · [Earlier v0.5.0 test with 44,721 messages](https://github.com/fantuz/OpenTheremin-Bridge/blob/v0.5.1/docs/windows-midi-services.md#live-usb-recovery-in-v050)

**Earlier tests with v0.4.0** covered [MIDI-OX and a second receiver](https://github.com/fantuz/OpenTheremin-Bridge/issues/4#issuecomment-7679943944).
Both matched all 2,658 messages after reconnection. That run took about
1.94 s from port return to first CC. The wait depends on when the device
returns during a retry interval, so two single runs cannot establish a
version difference. The maintainer also [confirmed rekordbox MIDI Learn and USB recovery](https://github.com/fantuz/OpenTheremin-Bridge/issues/4#issuecomment-7680422577)
on another PC. Hand-to-effect latency was outside these tests.

### Windows MIDI latency and delivery

In a separate test with simulated input on one Windows 11 PC, the
built-in port had lower median latency in all
24 matched comparisons. At 250 individual Control Changes per second,
the main test measured **0.126 ms built-in** and **0.258 ms via loopMIDI**.

The table combines all traffic patterns across the main and repeat tests.
Each route delivered all 23,000 timed messages in order. For example,
99% of messages on the built-in route arrived within 0.249 ms (p99).

| Windows route | Median | p99 | Maximum | Over 1 ms |
| --- | ---: | ---: | ---: | ---: |
| Built-in | 0.115 ms | 0.249 ms | 0.442 ms | 0 |
| loopMIDI | 0.272 ms | 0.513 ms | 4.279 ms | 2 |

Both delays over 1 ms affected the second CC in a pair on loopMIDI.
They did not recur in the repeat test. Their cause is unknown.
Neither route required a MIDI service restart.

A test harness built from v0.4.0 sent simulated CC7 and CC18 through real
Windows MIDI ports. We timed each message from Bridge parser input to a
WinMM receiver callback in the same process. The test excluded the physical
Theremin, USB, rekordbox and audio processing. It also excluded the
**0.96 ms on the serial wire** for a full three-byte CC at 31,250 baud.
These results cannot predict hand-to-effect latency or long-term
reliability on your PC.

[Results by traffic pattern and test method in issue #4](https://github.com/fantuz/OpenTheremin-Bridge/issues/4#issuecomment-7679456068)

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
- **No MIDI output on Windows**. For loopMIDI, check that the port exists,
  then choose **Refresh ports** in Bridge. For the built-in route, check
  [Windows MIDI status](docs/windows-midi-services.md#check-windows-midi)
  and start Bridge before scanning inputs. [Check each step of the signal path](docs/windows-midi-services.md#troubleshooting).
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
- **Missing `VCRUNTIME140.dll` or `MSVCP140.dll`**. The Bridge executables
  use the static C runtime. The optional Microsoft preview DLL needs the
  [Visual C++ v14 x64 Redistributable](https://aka.ms/vc14/vc_redist.x64.exe).
  If the base app itself fails on a clean extraction, report the package
  name and SHA-256 in [an issue](https://github.com/fantuz/OpenTheremin-Bridge/issues).

## Build and verify

Install a current stable Rust toolchain. In x64 PowerShell, run

```powershell
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets --all-features
cargo build --locked --release --all-features
./scripts/build-windows-midi.ps1 -OutputDir target/release
./scripts/verify-windows-static-crt.ps1 -Binary target/release/opentheremin-bridge.exe
./scripts/verify-windows-static-crt.ps1 -Binary target/release/opentheremin-bridge-gui.exe
./scripts/smoke-windows-release.ps1 -Binary target/release/opentheremin-bridge.exe -ChecksumFile target/release/opentheremin-bridge.exe.sha256
```

The executables are written to `target/release/`. CI repeats formatting,
linting and tests and builds on Windows, macOS and Ubuntu. The last four
commands are Windows-only. They build the MIDI host, check the three native
executables for Visual C++ Redistributable imports, exercise the CLI under a
minimal `PATH` and write its SHA-256 file. See the
[Windows build prerequisites](docs/windows-midi-services.md#build-from-source).
The release workflow also checks the executables extracted from each
archive and uploads the packages for review. See
[testing](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/testing.md)
for the hardware smoke procedure.

`cargo build --locked --release --features gui` builds the CLI and desktop
app without the extra Windows MIDI host. The desktop executable is
`target/release/opentheremin-bridge-gui`
(with `.exe` on Windows).

## Design and roadmap

- Parser, reconnect and latency design [Architecture](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/architecture.md)
- Paired firmware profiles and release provenance [Firmware compatibility](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/firmware-compatibility.md)
- [Windows 11 native MIDI setup and compatibility checks](docs/windows-midi-services.md)
- Static CRT, dependency inspection and clean-machine tests [Windows packaging](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/windows-packaging.md)
- Contribution and review requirements [Contributing](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/CONTRIBUTING.md)

## Licence

OpenTheremin Bridge is available under the [MIT licence](LICENSE). Third-party
Rust crates keep their respective licences.
