# Windows MIDI Services roadmap

## Current decision

The first Windows release sends MIDI through WinMM to an existing loopMIDI
port. This works with the user's current rekordbox workflow, avoids installing a
new kernel driver, and retains compatibility with Windows 10 and older Windows
11 configurations.

The bridge does not bundle, install or configure loopMIDI. It enumerates the
MIDI outputs already visible to Windows and connects only to the destination
the user selects.

## Why not require the new API immediately?

[Windows MIDI Services](https://microsoft.github.io/MIDI/) provides modern MIDI
1.0/2.0 transport APIs and supports app-owned virtual devices, but deployment
depends on a compatible Windows 11 release and installed service/runtime. See
Microsoft's [minimum requirements](https://microsoft.github.io/MIDI/kb/minimum-requirements/)
and [virtual-device application guidance](https://microsoft.github.io/MIDI/kb/virtual-device-app/).

Rekordbox visibility must also be proven. A virtual endpoint existing in the
new service is not enough unless a WinMM-oriented receiver sees and can learn
its messages through the compatibility layer.

## Backend boundary

The runtime keeps MIDI output behind a narrow interface with operations to:

- enumerate stable endpoint identities and display names;
- connect to exactly one endpoint;
- send one complete MIDI 1.0 message;
- report endpoint removal and send failures;
- close deterministically.

The parser and serial worker do not know whether the implementation is WinMM or
Windows MIDI Services. Backend changes therefore cannot alter MIDI framing.

## Implementation stages

1. **Baseline:** WinMM output through `midir`, loopMIDI supplied by the user.
2. **Detection:** report whether Windows MIDI Services and its SDK/runtime are
   available without making them mandatory.
3. **Experimental feature:** compile a 64-bit Windows MIDI Services output and
   app-owned virtual-device backend behind an explicit build/runtime switch.
4. **Compatibility matrix:** test current supported Windows releases, MIDI-OX,
   rekordbox and at least one additional DAW. Verify endpoint persistence,
   hotplug and cleanup after crashes.
5. **Promotion:** prefer the native endpoint only when availability and receiver
   compatibility are proven; retain loopMIDI/WinMM as a fallback.

## Out of scope

The project will not create an unsigned virtual MIDI kernel driver. Driver
installation, signing and system-wide lifecycle management introduce risks that
are unnecessary while loopMIDI and first-party Windows MIDI Services exist.

The bridge also will not silently create persistent system endpoints. A future
native endpoint must have an explicit name, ownership, cleanup behaviour and a
visible setting controlling whether it persists.

## Acceptance criteria

The Windows MIDI Services backend is ready for normal use only when:

- it introduces no extra parser copies or message transformation;
- three-byte CC delivery works at the current controller rate without loss;
- two-byte Channel Pressure and interleaved realtime tests pass;
- endpoint creation/removal is repeatable and leaves no orphaned devices;
- rekordbox can select and learn the endpoint;
- reconnect and shutdown behaviour match the WinMM baseline;
- measured latency and tail jitter are no worse than loopMIDI within the stated
  test tolerance.
