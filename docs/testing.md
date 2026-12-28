# Verification and testing

Automated tests exercise parsing, forwarding, reconnects and shutdown. Use
the hardware procedure below to check antenna calibration, CH340 drivers,
physical DIN wiring, loopMIDI configuration and rekordbox mapping.

## Automated suite

The parser test corpus covers:

- every channel-message length, including Program Change and Channel Pressure;
- running status across arbitrary serial read boundaries;
- realtime messages inserted before, between and after data bytes;
- all defined System Common lengths;
- empty, exact-limit, normal, oversized and unterminated SysEx;
- recovery when a channel status interrupts an overflowed SysEx;
- a new status interrupting a partial message;
- data without status and reserved status bytes;
- reset/reconnect clearing partial state;
- randomized byte streams that must never panic or grow without bound.

Port-selection tests use synthetic device lists. They verify exact
case-insensitive matches, unique substring matches, ambiguity rejection and
safe automatic serial selection. Tests must never depend on the developer's
actual COM or MIDI devices.

The macOS serial fixtures check that matching callout and dial-in paths
count as one candidate, explicit dial-in paths remain usable, and two
physical devices still require a choice. On macOS, an integration test
creates a temporary CoreMIDI destination and checks that `list` and the GUI
discovery worker both see it. The test needs no IAC configuration and sends
no MIDI traffic. Verify live forwarding separately with a receiver and a
Theremin using the [Mac setup](releasing.md#macos-apple-silicon-and-intel).

### Virtual MIDI source

The native loopback test feeds the session loop scripted serial reads and
connects a separate MIDI client to the source that Bridge creates. It checks
channel 2 CC7 and CC18, a held note and sustain on channel 16, cleanup during
an incomplete message, and delivery on all 16 channels after a simulated USB
disconnect. The receiver subscribes only once. Other tests reject empty or
overlong source names, prevent mixing output modes and exercise MIDI failure
and recovery without replay.

On macOS the default suite runs the loopback. On Linux the basic suite marks
it ignored so offline builds need no Sequencer access. Run the dedicated
test with `bash scripts/test-alsa.sh` when `/dev/snd/seq` is available.
The Linux CI job and tag build require this separate check. On hosted runners
that lack a usable Sequencer, the script boots a temporary offline guest with
an Ubuntu kernel to run the same compiled test. No guest or extra software is
installed by the Bridge packages.

For a hardware check select **Create virtual port — OpenTheremin MIDI**,
start Bridge, and subscribe in a second app. Confirm both antennas produce
the expected controller messages, unplug and reconnect the instrument, then
confirm reception resumes without subscribing again. Stop Bridge and check
that its source disappears. Repeat with an existing destination to cover both
routes. Record the app, OS, serial device, version, channels and CC values.

The CLI tests exercise the MIDI discovery deadline with both a normally
exiting child process and a deliberately stalled one. For the timeout case,
check that the child is terminated and reaped. On Windows Sandbox, a
`MIDI outputs unavailable: enumeration timed out` line after the serial
section shows that the diagnostic returned partial results. A separate
healthy-host check is still needed to verify native MIDI enumeration.

Core pipeline tests feed synthetic serial chunks into the real parser and a
capturing MIDI-send closure. They assert byte-for-byte output, strict-profile
filtering, output-error accounting and no replay of partial input after a
stream reset.

Session tests drive the production reconnect loop with scripted serial reads,
MIDI sends and a simulated clock. They check startup drain accounting across
failures, timeouts, interrupted messages, retry backoff from 250 ms to five
seconds, endpoint loss, active-note cleanup and handle lifetimes. A separate
GUI worker test closes the parent pipe and verifies that the child finishes
cleanup before exit.

On Windows, `cargo test --locked --lib --all-features usb_recovery` runs a
simulated COM11 outage, including a busy driver, Stop, a failed inventory
check and expiry of the one-minute window. The long-outage test models
[the v0.5.0 unplug](windows-midi-services.md#live-usb-recovery-in-v050).
It uses a simulated clock and short startup drains. The opt-in Windows
WinMM tests also simulate a missing COM port and check that a real
subscriber gets all 25 expected events across the early retry.

For a hardware comparison, keep the same V4, USB socket, DTR setting,
31,250 baud and 1.5 s startup grace. Keep both receivers attached.
Alternate the published build and the candidate. Vary the unplug interval
across short gaps, 30–40 s and more than 60 s. Log port return, successful
open, first CC and the full CC7/CC18 sequence separately. Compare medians
and tails over repeated runs. Verify no extra resets, input reselection,
stray events, lost complete messages or service restarts.

The [UART fixtures](../tests/fixtures/README.md) cover fresh and saved firmware
profiles, running status and malformed startup input. Rust tests try every
two-chunk split and compare exact messages and counters. A full session also
replays the saved firmware trace one byte at a time.

Run locally:

```text
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets --all-features
cargo build --locked --release --all-features
```

## Continuous integration

GitHub Actions runs the suite on:

- Windows, exercising the WinMM compile path;
- macOS, exercising CoreMIDI;
- Ubuntu, exercising ALSA and serial enumeration.

Ubuntu installs the ALSA, libudev and `pkg-config` development packages before
building. Formatting and Clippy are required with warnings treated as errors.
An additional job checks the declared Rust 1.85 minimum. The release build is
compiled on every platform even though CI artifacts are not yet presented as
signed releases.

The [firmware contract workflow](../.github/workflows/firmware-contract.yml)
rebuilds v2.3.0 and v2.3.1 for MIDI only, Audio + MIDI and variable-length
messages. It compares the simulated UART bytes and SHA-256 hashes against
each release's fixtures on Windows, macOS and Linux. Rust tests replay the
captured streams across every possible two-chunk split. An additional Ubuntu
job checks the firmware's current `main` against the v2.3.1 fixtures. A separate
Ubuntu job verifies both v2.4.0-rc.3 HEX digests and four UART streams.
The Rust session test drains synthetic startup bytes on each connection and
checks that a partial frame cannot cross a reconnect. The workflow
runs on pull requests, pushes to `main`, manual dispatch, and weekly to
detect changes made only in the firmware repository.

On `x86_64-pc-windows-msvc`, [`.cargo/config.toml`](../.cargo/config.toml)
enables Rust's `crt-static` target feature. The Windows CI job then runs:

```text
./scripts/verify-windows-static-crt.ps1 -Binary target/release/opentheremin-bridge.exe
```

The script locates the Visual C++ toolchain's `dumpbin.exe`, parses the PE
dependency table and fails on versioned Visual C++ Redistributable families:
`VCRUNTIME`, `MSVCP`, `MSVCR`, `CONCRT`, `VCOMP`, `VCCORLIB`, `VCAMP`, MFC/MFCM
and ATL. Requiring a version digit avoids false positives for Windows system
DLLs such as `MFCORE.DLL` and `MSVCP_WIN.DLL`. The script also fails closed if
no dependencies can be parsed and self-checks representative allowed and
forbidden names on every run. This guards the portable-package contract against
a toolchain or native-dependency change; it does not replace a clean-machine
launch test.

The Windows job also runs `scripts/smoke-windows-release.ps1`. That script
copies the executable to a new temporary path containing spaces, reduces
`PATH` to Windows system directories, runs `--version`, `--help` and `list`,
and writes a SHA-256 sidecar. CI uploads the EXE, checksum, Cargo manifest and
lockfile, verification scripts, and packaging notes as a 14-day review
artifact. GitHub-hosted CI cannot access the real Theremin or prove the state
of a separately managed clean Windows installation.

The separate [release workflow](releasing.md) tests the executables unpacked
from the Windows, macOS and Linux release archives. It records each target,
runner, version and dependency report alongside the archive and its checksum.

## Windows package portability

For a release candidate, perform all of these checks on the exact executable
that will be archived:

1. Build with the locked dependency graph and the repository configuration.
2. Run the PE import check above and record the complete dependency list.
3. Record the executable and archive SHA-256 values.
4. Extract the archive into a new path containing spaces and run `--version`,
   `--help` and `list` with no Rust or Visual Studio directories on `PATH`.
5. Launch it on a clean Windows 11 VM or Windows Sandbox that has never had the
   Visual C++ Redistributable installed.
6. Repeat the COM-to-loopMIDI hardware smoke because static linkage produces a
   different executable from every previously tested dynamic build.

Static CRT linkage removes this particular redistributable prerequisite, but
the executable still depends on supported Windows APIs, the CH340 driver and a
MIDI destination. See [Windows packaging](windows-packaging.md) for rationale,
servicing responsibilities and release evidence.

## Windows hardware smoke test

Test the [two Windows routes](windows-midi-services.md) one at a time
on the same COM port. Use a controller running the 31,250-baud firmware,
a working USB serial driver and MIDI-OX. Close Serial Monitor and any other
converter. Start with monitoring set to **Decoded**.

| Route | Prepare before Start | Select as MIDI-OX input after Start | Expected after Stop |
| --- | --- | --- | --- |
| Existing loopMIDI | Start loopMIDI and choose its existing port in Bridge | The same port name | Port remains available while loopMIDI runs |
| Built-in Windows MIDI | Select **Create virtual port — OpenTheremin MIDI** and check **Windows MIDI ready** | **OpenTheremin MIDI** | Bridge removes the port and the service stays responsive |

1. Start Bridge, wait for the startup grace period and select only the
   matching input in MIDI-OX. Leave the matching output unselected.
2. With fresh controller settings, move the volume-loop hand alone.
   Confirm channel 2, CC7 (`B1 07 vv`). Then move the pitch-rod hand alone
   and confirm CC18 (`B1 12 vv`). Record any saved channel or CC changes.
3. Tap Mute. On the default channel, confirm `B1 7B 00` and `B1 78 00`.
   A Note Off can precede them. Return to Play.
4. Leave the instrument stationary for 60 seconds. Check for unexpected
   `F2`, `F6`, Program Changes or growth in parser and output errors.
5. Unplug and reconnect USB. Check that delivery resumes after startup
   without a partial message. Record whether the receiver stayed subscribed.
6. Stop Bridge and check the COM handle is free. Check the expected port
   behavior above, restart Bridge and confirm delivery. Repeat once with
   the receiver closed before Stop and once with it still listening.
7. Confirm both assignments independently in the target application.
   Record any need to rescan or relearn the input.

Record the Bridge version, firmware commit and HEX checksum, Windows build,
CH340 driver, port names, receiver capture and the loopMIDI version or
Windows MIDI API source. See the [firmware compatibility contract](firmware-compatibility.md).

## Latency measurement

For a Windows comparison, use the same PC, USB port, firmware, input
sequence and receiving app. Test one route at a time with the Bridge
monitor off. Allow startup to finish before measuring. Record three
events for each message on a common time base.

1. The first start bit on ATmega328P TX, or the end of the third byte.
   State which reference you used, as only the first includes wire time.
2. Bridge dispatch of the complete message.
3. Receipt in a MIDI monitor or test MIDI input callback.

Software timestamps alone cannot measure the full path. Count dropped
and duplicate messages separately from latency.

Report median, 95th and 99th percentile latency and the worst observed sample.
Run the test both idle and under representative desktop load.

## Phone companion

CI runs the two-page test in Chromium. It checks that a local pad or
piano press can take over a phone note and release it, that Stop cancels
a pending USB connection, and that fragmented simulated serial input
produces the expected controllers. The test uses no physical devices.

With Node, Playwright and Chromium available, run
`node scripts/test-companion.cjs`. Set `BROWSER_CHANNEL=msedge` to use an
installed Edge. The test pairs an offline desktop page with a local copy
served by Playwright at the phone URL. It requires local WebRTC connectivity.
It exercises real data channels, simulated tilt, keyboard notes, Web MIDI
output through a test sink, silence on stalled input and invalid-frame shutdown.

The desktop receiver accepts one negotiated channel. Each three-byte frame
contains two seven-bit pitch bytes and one seven-bit level. The sender samples
at about 30 Hz, skips backed-up updates and sends no audio. The receiver holds
only the latest frame and releases its voice after 500 ms without updates.
Disconnecting or using a local pad or key also releases the remote voice.
The connection uses manual invitation and reply exchange with no STUN or TURN
service. Guest Wi-Fi, firewall rules or browser local-network policies may
prevent pairing. Codes contain connection information and expire while waiting
for a peer. Exchange them only between your own devices.

For a physical check, follow the [pairing steps](../README.md#phone-theremin).
On the desktop, choose an existing test MIDI destination and watch channel 2
CC7 and CC18. Check phone rotation, recentering, Stop, tab switching and network
loss. Record the phone, OS versions, both browsers and MIDI endpoint used.
Simulated tilt does not establish compatibility with a physical phone.

## Release gate

For each stable platform, record passing CI, a clean-host launch and a real
31,250-baud serial-to-MIDI smoke test for the exact archive hash. A portable
Windows artifact also needs a passing PE import check and a Windows 11 launch
without a preinstalled Visual C++ Redistributable. On macOS use a CoreMIDI
destination. On Linux use ALSA Sequencer. Windows MIDI Services requires its
own backend and platform evidence.
