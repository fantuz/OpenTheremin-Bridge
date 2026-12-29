# OpenTheremin V4 UART fixtures

The files here preserve the **v2.3.0** baseline. The [v2.3.1 captures](v2.3.1/)
have their own [checksums](v2.3.1/SHA256SUMS). CI checks both pinned releases
on Windows, macOS and Linux. It checks firmware `main` against v2.3.1 on Linux.
Each comparison uses the expected revision explicitly. A mismatch fails the job.

## Firmware v2.3.0

The original fresh and saved streams come from the [v2.2.0 firmware simulator](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI/blob/1ba3094b90e393261df7b6c403d3e5634273d61b/tests/check-midi.cjs)
at commit `1ba3094b90e393261df7b6c403d3e5634273d61b`. Each file contains raw
UART bytes. [SHA256SUMS](SHA256SUMS) records the SHA-256 of each file.

The target is an Arduino Uno at 16 MHz with Arduino AVR Boards 1.8.8.
The two original simulator runs use `OT_MIDI_BAUD=31250` (8N1), `OT_MUTE_AUDIO=1`,
`OT_MIDI_SCHEDULER_TICKS=141` and `OT_MIDI_WINDOW_BYTES=12`. Both use phase
0 and the harness's baseline stimulus with a mute press at 80 ms.
The firmware harness checks MIDI framing, CC assignments,
the active note and the final panic sequence. [The capture hook](capture-uart.cjs)
observes the AVR8js UART callback before the firmware harness decodes messages.

The [v2.3.0 audio scenario](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI/blob/e92500a2bf09ef4db93c876e9aa614b59f3a5ca0/tests/check-midi.cjs)
uses `OT_MUTE_AUDIO=0` and `--audio-enabled --audio-play`. It exercises the DAC,
the three registers and eight timbres, then presses Mute after volume edges stop.
The original muted captures remain byte-for-byte compatible with v2.2.0.

| Input | Origin | Expected Bridge output |
| --- | --- | --- |
| `fresh.uart` | Simulator, default build and fresh settings, `OT_MIDI_THREE_BYTE_ONLY=1` | 22 messages, 66 bytes. Channel 2 CC7 and CC18, then velocity-zero Note On, CC123 and CC120. |
| `audio.uart` | Audio + MIDI, fresh settings, 31,250 baud | 28 messages, 84 bytes. Channel 2 CC7 and CC18 followed by the three mute messages. |
| `saved.uart` | Simulator, `OT_MIDI_THREE_BYTE_ONLY=0`, `--saved --variable-length` | 64 messages, 185 bytes. Channel 3 CC11, CC16/48, Channel Pressure, bend and notes. The final panic releases note 84, then sends CC123 and CC120. |
| `running.uart` | Synthetic, remove consecutive repeated statuses from `fresh.uart` | Same messages as fresh. Restore 19 omitted statuses. |
| `startup.uart` | Synthetic, prefix `2A F1` to `fresh.uart` | Same messages as fresh. Count one stray byte and one truncated message if this prefix reaches the parser. |

The Bridge tests compare decoded and forwarded frames against the explicit
status bytes in the baseline captures at every possible split point. The
expected diagnostic counters are zero except where listed above.

## Firmware v2.3.1

The [volume response change](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI/blob/eac880cfcc0cc537ee56ebdec1cf2a973466d9e4/docs/volume-response.md)
changes the timing and number of updates. The default stream still uses
channel 2, CC7 and CC18 at 31,250 baud. These captures use the same three
build profiles, phase and scenarios as above, with the [v2.3.1 simulator](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI/blob/eac880cfcc0cc537ee56ebdec1cf2a973466d9e4/tests/check-midi.cjs)
at commit `eac880cfcc0cc537ee56ebdec1cf2a973466d9e4`.

| Input | UART bytes | Expected Bridge output |
| --- | ---: | --- |
| `fresh.uart` | 60 | 20 messages including the three mute messages |
| `audio.uart` | 72 | 24 messages including the three mute messages |
| `saved.uart` | 180 | 62 variable-length messages with pressure, pitch bend and note 84 released on mute |
| `running.uart` | 43 | Same 20 messages as fresh with 17 omitted statuses restored |
| `startup.uart` | 62 | Same 20 messages as fresh with one stray byte and one truncated message counted |

For this capture the MIDI-only and Audio + MIDI builds matched the SHA-256
digests of the [published HEX files](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI/releases/tag/v2.3.1).
Replaying those release images in AVR8js produced identical UART bytes to
the local builds. The saved profile is a separate test build. These checks
cover simulated UART output and Bridge forwarding, independent of USB hardware.

## Firmware v2.4.0-rc.3

One additional Ubuntu job builds the [RC3 sketch](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI/tree/789f5cc201ed38de8b4745b7ac140d887f15e490)
at `789f5cc201ed38de8b4745b7ac140d887f15e490`. The script checks both HEX
files against the pinned [release digests](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI/releases/download/v2.4.0-rc.3/SHA256SUMS)
before simulating at 31,250 baud. MIDI only uses `OT_ADAPTIVE_CC7=1`.
Audio + MIDI uses `OT_MUTE_AUDIO=0` and `OT_EARLY_VOLUME_STAMP=1`.
The [four UART captures](v2.4.0-rc.3/SHA256SUMS) use phase 0 and synthetic settings.

| Input | Simulator options | Messages | Bytes |
| --- | --- | ---: | ---: |
| `fresh.uart` | MIDI only, defaults | 20 | 60 |
| `audio.uart` | Audio + MIDI, `--audio-enabled --audio-play` | 25 | 75 |
| `saved.uart` | MIDI only, `--saved` | 61 | 183 |
| `audio-saved.uart` | Audio + MIDI, `--audio-enabled --saved` | 65 | 195 |

Fresh settings send channel 2 CC7 and CC18. Saved settings send channel 3
CC11, CC16/48, pitch bend and notes. Both builds use three-byte messages.
The stable fixtures retain separate two-byte Channel Pressure coverage.
Rust checks all 517 split points and the final mute sequence. The session
test reads one byte at a time, unplugs during a partial CC and restarts with
the saved mapping. A simulated 10 ms startup drain discards `2A F1` on
first open and `55 F6` on reconnect. These prefixes are synthetic.
No board or USB driver is involved.

## Reproduce

Use Node.js 20.19.0, Arduino CLI 1.5.1 and a separate firmware checkout
at the chosen tag. The lockfile pins AVR8js 0.21.1. From the Bridge repository,
run the following with the firmware directory and matching baseline.

```sh
arduino-cli core install arduino:avr@1.8.8
npm --prefix ../OpenTheremin_V4_with_MIDI/tests ci --ignore-scripts
node scripts/check-firmware-fixtures.cjs ../OpenTheremin_V4_with_MIDI v2.3.1
cargo test --locked --lib uart_contract
```

For the original captures, use a v2.3.0 checkout and pass `v2.3.0`.
Omitting the version retains the original v2.3.0 comparison.

For RC3 use the pinned checkout above, install the same test dependencies
and pass `v2.4.0-rc.3`. Run `cargo test --locked --lib rc3_` for both Rust tests.

The Node check builds the selected profiles in temporary directories and compares
each simulated byte and checksum with the committed fixtures. The Rust tests
use only the committed files. For a deliberate contract change, run the Node
command with an explicit version followed by `--write`. Review the new bytes
and hashes, then update the firmware revision, expectations and test results
in the same change.
