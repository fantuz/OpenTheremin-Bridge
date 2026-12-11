# Firmware compatibility and release pairing

OpenTheremin Bridge and the controller firmware are separate projects with a
small wire-level contract. The firmware emits a MIDI 1.0 byte stream through
the ATmega328P UART. The CH340 presents the same transmit signal as a Windows
COM port, and this bridge parses and forwards it to a selected MIDI output.
There is no configuration handshake, shared source dependency or submodule.

The paired firmware project is
[`fantuznet/OpenTheremin_V4_with_MIDI`](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI),
with its current controller candidate in
[PR #1](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI/pull/1).
The bridge candidate is tracked in
[PR #5](https://github.com/fantuz/OpenTheremin-Bridge/pull/5).

## First paired profile

The conservative first release pair uses:

```text
firmware: OT_MIDI_BAUD=31250
          OT_MIDI_THREE_BYTE_ONLY=1
          OT_MUTE_AUDIO=1
bridge:   --baud 31250
          --dtr assert
          1500 ms startup grace
```

The matching firmware source payload at `abbb59e` and bridge code at `1c983ad`
are the first candidate code points for the live result. A release manifest
must still identify the exact firmware HEX actually flashed and its SHA-256; a
source match alone does not prove which binary was on the board.

The Windows CH340 -> COM -> bridge -> loopMIDI path has produced stable
three-byte controller messages with no parser or MIDI-output errors. This is a
core transport validation, not completion of the full hardware checklist.

## Profile matrix

| Firmware profile | OpenTheremin Bridge | Legacy fixed-triplet converter | Physical MIDI OUT |
|---|---|---|---|
| 31,250, `OT_MIDI_THREE_BYTE_ONLY=1` | Supported and first paired profile | Protocol shape is compatible, but the old Java/Processing path is legacy and has proved host-sensitive | Protocol-compatible; the current test unit's soldered circuit is not yet verified |
| 31,250, `OT_MIDI_THREE_BYTE_ONLY=0` | Supported, including two-byte Channel Pressure | Not compatible: grouping bytes in threes loses framing | Standard MIDI framing; physical circuit still requires its own test |
| 115,200, `OT_MIDI_THREE_BYTE_ONLY=1` | USB-only diagnostic when both sides select 115,200 | Historically possible, not part of the paired release | Invalid DIN MIDI baud; disconnect or disregard the physical output |

The firmware also accepts 57,600 for USB-only investigation, but it is not a
release profile and must never be described as DIN-compatible. The bridge baud
must always equal the firmware baud.

## Runtime configuration boundary

With fresh firmware settings, the expected continuous controllers are channel
2 loop CC7 (`B1 07 vv`) and rod CC18 (`B1 12 vv`). A valid v2 EEPROM record can
change the channel, CC assignments and note lifecycle. Because the UART path is
one-way, the bridge cannot discover those settings and must not rewrite or
guess them. Diagnose an unexpected but well-framed status/controller pair at
the firmware menu and EEPROM layer.

`OT_MIDI_THREE_BYTE_ONLY=1` suppresses Channel Pressure only to preserve the
conservative three-byte stream. The bridge parser already understands standard
two-byte `Dn vv` Channel Pressure, running status, System Common, realtime and
bounded SysEx, so a later expressive profile can set the option to 0 without a
bridge parser change.

## Release contract

The projects remain independently buildable and versioned. Proposed names for
the first paired candidates are firmware `v2.2.0-rc.1` and bridge
`v0.1.0-rc.1`; each release note should name the exact peer tag and commit
rather than depending on "latest".

Record at least:

- firmware repository, tag, commit, three build definitions and HEX SHA-256;
- bridge repository, tag, commit, executable SHA-256 and command line;
- Windows version, CH340 driver version, loopMIDI version and endpoint names;
- MIDI-OX or equivalent capture for panic, continuous controllers and a
  stationary interval;
- disconnect/reconnect result and any physical-DIN limitation.

Cross-repository regression fixtures should be copied as small, immutable byte
streams with source commit, build flags, capture/generation method and checksum.
Do not couple the repositories through a submodule or generated build output.
