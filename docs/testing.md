# Verification and testing

Passing automated tests proves parsing and the pure byte-to-message pipeline. It does
not prove antenna calibration, CH340 driver behaviour, physical DIN wiring,
loopMIDI configuration or rekordbox mapping. Those boundaries are tested
separately.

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

Core pipeline tests feed synthetic serial chunks into the real parser and a
capturing MIDI-send closure. They assert byte-for-byte output, strict-profile
filtering, output-error accounting and no replay of partial input after a
stream reset. OS handle opening, timed reads and reconnect scheduling still
require hardware tests or a future injectable transport layer.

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

Do not label a build stable until all CI jobs pass and at least one real Windows
hardware run completes the smoke test. Native macOS/Linux endpoints and Windows
MIDI Services require their own platform evidence before being advertised as
supported rather than experimental.
