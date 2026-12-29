# Firmware compatibility and release pairing

OpenTheremin Bridge and the controller firmware are separate projects with a
small wire-level contract. The firmware emits a MIDI 1.0 byte stream through
the ATmega328P UART. The CH340 presents the same transmit signal as a Windows
COM port, and this bridge parses and forwards it to a selected MIDI output.
There is no configuration handshake, shared source dependency or submodule.

The current pair is the [Arduino controller firmware v2.3.1](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI/releases/tag/v2.3.1)
and [OpenTheremin Bridge v0.5.2](https://github.com/fantuz/OpenTheremin-Bridge/releases/tag/v0.5.2).
The [firmware project](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI)
provides the Arduino sketch, HEX, checksum and flash instructions. The Bridge
release provides the desktop and command-line apps for Windows, macOS and Linux.

## Paired profile

Both v2.3.1 HEX files work with the same Bridge settings. The default controller uses the following build options.

```text
firmware: OT_MIDI_BAUD=31250
          OT_MIDI_THREE_BYTE_ONLY=1
          OT_MUTE_AUDIO=1
bridge:   --baud 31250
          --dtr assert
          1500 ms startup grace
```

The Audio + MIDI image changes `OT_MUTE_AUDIO` to `0`. Sound comes from
the board’s Audio jack. USB serial still carries MIDI. Switching images
preserves valid v2 settings. No change in the Bridge parser is needed.

In the [Bridge v0.5.1 hardware test](windows-midi-services.md#released-bridge-and-firmware),
MIDI-OX received both controls through the built-in Windows port with
v2.3.1 Audio + MIDI. They resumed 1.891 s after COM11 returned. The
automated [firmware contract](../.github/workflows/firmware-contract.yml)
rebuilds v2.3.0, v2.3.1 and firmware `main` separately. A separate Ubuntu
check covers both v2.4.0-rc.3 images for testing only.

The [Windows USB recovery comparison](windows-midi-services.md#usb-recovery-comparison)
tested the change included in v0.5.1 on a physical V4. Keep the same
firmware, 31,250 baud and startup settings when updating Bridge.

With [Bridge v0.5.0 on Windows 11](windows-midi-services.md#live-usb-recovery-in-v050),
two receivers each matched 44,721 channel 2 CC7 and CC18 messages from
a physical V4 at 31,250 baud. Both controls resumed automatically after
a USB disconnect. This test used the built-in MIDI port.

In a one-minute Windows 11 test of v2.3.0 Audio + MIDI and
Bridge v0.4.0, two WinMM receivers each matched all 7,358 complete events
on the native virtual port (6,733 CC7 and 625 CC18, channel 2).
A separate speaker test confirmed sound. The test did not measure analog
latency. See [Windows input timing](windows-midi-services.md#troubleshooting)
if the port appears before Bridge connects.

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
both v2.3.0 and v2.3.1 and checks the firmware's current `main` for drift
against v2.3.1. The pinned [RC3 comparison](../tests/fixtures/README.md#firmware-v240-rc3)
keeps its own release HEX hashes and UART fixtures.

For an intentional change, review both wire formats and update the fixture
provenance, expected messages and pinned CI revision together. An unplanned
change in either parser output or emitted bytes fails verification.
