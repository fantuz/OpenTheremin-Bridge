# Firmware compatibility and release pairing

OpenTheremin Bridge and the controller firmware are separate projects with a
small wire-level contract. The firmware emits a MIDI 1.0 byte stream through
the ATmega328P UART. The CH340 presents the same transmit signal as a Windows
COM port, and this bridge parses and forwards it to a selected MIDI output.
There is no configuration handshake, shared source dependency or submodule.

The current pair is the [Arduino controller firmware v2.2.0](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI/releases/tag/v2.2.0)
and [OpenTheremin Bridge v0.2.2](https://github.com/fantuz/OpenTheremin-Bridge/releases/tag/v0.2.2).
The [firmware project](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI)
provides the Arduino sketch, HEX, checksum and flash instructions. The Bridge
release provides the desktop and command-line apps for Windows, macOS and Linux.

## Paired profile

The controller profile uses these settings.

```text
firmware: OT_MIDI_BAUD=31250
          OT_MIDI_THREE_BYTE_ONLY=1
          OT_MUTE_AUDIO=1
bridge:   --baud 31250
          --dtr assert
          1500 ms startup grace
```

Live forwarding from the CH340 through loopMIDI into MIDI-OX passed on
Windows with Bridge v0.2.0-rc.2. The firmware release records the board-tested
HEX and its checksum. macOS and Linux live forwarding, physical DIN output,
and firmware TX timing have separate hardware checks to complete.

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

The projects are independently buildable and versioned. Record the exact
peer tag and commit for any specific release pairing or hardware test.

Record at least:

- firmware repository, tag, commit, three build definitions and HEX SHA-256;
- bridge repository, tag, commit, executable SHA-256 and command line;
- Windows version, CH340 driver version, loopMIDI version and endpoint names;
- MIDI-OX or equivalent capture for panic, continuous controllers and a
  stationary interval;
- disconnect/reconnect result and any physical-DIN limitation.

## UART regression checks

The [versioned UART fixtures](../tests/fixtures/README.md) record the producer
commit, flags, simulator procedure, expected messages and SHA-256 checksums.
Cargo uses these local bytes directly. The separate CI comparison rebuilds
the paired commit and also checks the firmware's current `main` for drift.
For an intentional change, review both wire formats and update the fixture
provenance, expected messages and pinned CI revision together. An unplanned
change in either parser output or emitted bytes fails verification.
