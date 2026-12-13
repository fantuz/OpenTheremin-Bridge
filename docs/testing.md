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
also rebuilds the paired Uno firmware and compares simulated UART bytes and
SHA-256 hashes on Windows, macOS and Linux. An additional Ubuntu job runs
the same comparison against the firmware's current `main`. The workflow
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

The core Windows transport has been observed on a real controller at 31,250
baud: CH340 serial opened with asserted DTR, decoded channel-2 CC messages were
forwarded to loopMIDI, and parser/output-error counters remained zero. The
items below remain the release checklist; that focused observation does not
implicitly mark unrecorded rows complete.

Prerequisites:

- verified OpenTheremin controller firmware at 31,250 baud;
- CH340 driver exposing the board as a COM port;
- loopMIDI port named `Theremin OUT`;
- MIDI-OX monitoring that port;
- Arduino Serial Monitor and every other bridge closed.

Procedure:

1. List ports and record the selected COM port and MIDI destination.
2. Start the bridge with decoded monitoring enabled. Confirm that any bytes
   discarded during the startup grace period are reported explicitly.
3. Move only the volume-loop hand. Confirm channel-2 `B1 07 vv` and a smoothly
   changing value.
4. Move only the pitch-rod hand. Confirm channel-2 `B1 12 vv`.
5. Tap Mute. Confirm `B1 7B 00` and `B1 78 00` (a Note Off can precede them).
6. Leave the instrument stationary for 60 seconds. Confirm no `F2`, `F6`, random
   Program Change or parser-error growth.
7. Disconnect and reconnect USB. Confirm an explicit disconnected state,
   automatic recovery and no partial MIDI message on reconnection.
8. Stop the bridge. Confirm the process releases the COM and MIDI handles.

Record the bridge version, firmware commit, Windows version, CH340 driver,
loopMIDI version, selected endpoint names and MIDI-OX capture. Also record the
firmware build definitions and SHA-256 of the exact HEX flashed; see the
[firmware compatibility contract](firmware-compatibility.md).

## Latency measurement

Software timestamps help diagnose batching but are not sufficient for an
end-to-end claim. A release measurement should correlate:

1. the ATmega328P TX transition or complete third serial byte;
2. the bridge's message-dispatch timestamp;
3. receipt in a MIDI monitor or a test MIDI input callback.

Report median, 95th and 99th percentile latency and the worst observed sample.
Run the test both idle and under representative desktop load.

## Release gate

For each stable platform, record passing CI, a clean-host launch and a real
31,250-baud serial-to-MIDI smoke test for the exact archive hash. A portable
Windows artifact also needs a passing PE import check and a Windows 11 launch
without a preinstalled Visual C++ Redistributable. On macOS use a CoreMIDI
destination. On Linux use ALSA Sequencer. Windows MIDI Services requires its
own backend and platform evidence.
