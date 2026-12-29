# Architecture

## Goals

OpenTheremin Bridge must preserve a MIDI 1.0 byte stream from a serial device,
publish validated messages to a selected native MIDI destination, reconnect
predictably, and explain every dropped or malformed byte through bounded
counters. The controller path must remain useful at 31,250 baud without a Java
runtime.

Bridge forwards in one direction. The Theremin owns the antenna calibration
and MIDI assignments. The receiving application maps messages to actions.

## Data path

The Windows GUI and CLI select one of two outputs for each serial stream.

```text
OpenTheremin V4 → CH340 USB serial (31,250 baud, 8-N-1)
                         ↓
            Bridge MIDI parser and profile
                         ↓
                one selected output
                         ├─ WinMM → loopMIDI ──────────┐
                         └─ host → Windows loopback ───┤
                                                       ↓
                                              MIDI-OX or rekordbox
```

[Compare Windows setup, timing and recovery](windows-midi-services.md).

The worker opens the serial handle for each session. An existing MIDI
destination is also reopened per session. A virtual MIDI source belongs to
the worker across serial sessions so subscribers keep their connections.
The session reads from `std::io::Read` and sends complete messages through
`MidiSink`. The native backend uses `serialport` for input and the selected MIDI
backend for output. Tests can simulate the serial stream while keeping a
real MIDI receiver attached.

## MIDI stream parser

The parser consumes bytes incrementally and never depends on serial read chunk
boundaries. It implements:

- three-byte channel messages (`8n`, `9n`, `An`, `Bn`, `En`);
- two-byte channel messages (`Cn`, `Dn`);
- channel running status;
- System Common lengths for `F1`, `F2` and `F3`, plus `F6`;
- realtime bytes emitted immediately without disturbing a partial message;
- bounded SysEx from `F0` through `F7`, including realtime interleaving;
- cancellation of running status by System Common/System Exclusive status;
- resynchronisation when a new status interrupts an incomplete message.

Reserved or orphaned bytes, interrupted messages and SysEx overflow increment
separate counters. After overflow, data bytes are discarded. `F7` closes the
discarded SysEx; another non-realtime status is treated as resynchronisation so
an unterminated damaged message cannot suppress the stream indefinitely.

The default OpenTheremin profile forwards Note Off, Note On, Control Change,
Channel Pressure and Pitch Bend. It counts filtered messages separately.
The generic MIDI profile allows all parsed messages. Neither profile
remaps the channel, CC number or value.

## Reconnection and identity

Each attempt resolves the serial input. A numbered Windows COM address always requires
an exact match, ignoring case. Selecting `COM11` can never open `COM110`.
The `auto` selector accepts exactly one CH340-like candidate. Select the
new address if Windows renumbers the port.

The GUI uses exact selections. When opening an existing MIDI destination,
the CLI tries a case-insensitive exact name before a unique substring.
After the first successful MIDI open, the backend keeps the resolved name
for this run, even if opening the serial port then fails. Every retry must
find exactly one output with that exact name. Reordering is safe. A missing
or duplicated name triggers another retry when reconnect is enabled.
A single replacement with the identical name cannot be distinguished by
name alone. Virtual sources bypass this lookup.

A disconnect closes the old handle, resets partial parser state and enters
bounded exponential backoff. After a successful open, the next disconnect
restarts at the shortest delay. Reconnection never replays a partial message.

### Windows USB recovery

After a previously opened, explicitly numbered COM port drops, Bridge
can check the serial inventory every 500 ms for up to one minute. These
checks start only after a normal retry finds that exact port missing.
They never open the serial port, toggle DTR, increment retry counters or
send MIDI. If the name reappears, the regular connection path checks it again
before opening. A port name identifies a Windows address. A different
device assigned to that same address can still be selected.

The ordinary delays are 250 ms, 500 ms, 1 s, 2 s, 4 s and then 5 s.
Startup with a missing device, `auto`, partial selectors, busy ports,
ambiguous names, enumeration errors and MIDI failures keep that schedule.
An inconclusive check leaves the original deadline in place. The extra
checks end after one minute. If a driver is slow or busy, reopening can
take longer than the check interval. The default 1.5 s startup grace
still runs after every successful open.

### MIDI source lifetime

`MidiTarget::Virtual` skips destination lookup. On macOS and Linux, `midir`
creates the source. On Windows, the native host creates a temporary
loopback pair. The Windows GUI requires explicit selection to create it.
The CLI defaults to the existing `Theremin OUT` destination.

An interrupted serial session triggers cleanup on the current output.
The parser and note state then reset. A serial retry keeps a working
virtual source open. For an existing destination, Bridge reopens its
connection while the external port remains under the other app's control.
A Windows native host failure ends the route. Check the error, then
use **Refresh ports** before restarting. Bridge never silently switches
from one output to another.

Opening an Arduino-style port can toggle DTR and reset the device. The runtime
therefore makes DTR policy explicit. It defaults to asserted, matching common
Arduino/Processing behavior, while preserve and deassert modes support unusual
USB-serial wiring and diagnosis. A startup grace period actively drains and
counts bytes so boot noise or stale controller state is not delivered as a
burst after the delay.

## Teardown

Each session counts successfully delivered Note On messages per channel and
key. Note Off and velocity-zero Note On remove one instance. Channel panic
messages clear that channel. The worker also tracks sustain (CC64) per channel.

On Stop, Ctrl-C, or a connection error, the worker attempts one Note Off for
each outstanding Note On and releases held sustain through the original MIDI
connection. If more than 128 voices accumulate on one channel, cleanup falls
back to a single All Notes Off on that channel. An incoming channel panic
resets this fallback. A CC7/CC18-only session needs no cleanup. The worker
counts failed cleanup sends as output errors and keeps the forwarding counters
specific to input traffic. It discards the session state before reconnecting.
An unavailable device can prevent cleanup from reaching the receiver.
On Windows the GUI allows up to 750 ms to stop an existing-output worker
or 12 seconds for a native port worker to finish cleanup and check the
service. These shutdown limits do not delay normal message delivery.

## Backpressure

The forwarding loop parses a fixed 256-byte read buffer and sends each
complete allowed message synchronously. This keeps application memory bounded and
preserves order, but a MIDI backend that blocks for too long can delay serial
reads. A future queued design must define a fixed capacity before it is added.
If coalescing is ever introduced, only superseded continuous controller or
Pitch Bend values may be replaced. Note Off, All Notes Off and All Sound Off
must never be intentionally discarded.

The runtime exposes at least these counters:

- serial bytes read;
- complete MIDI messages and MIDI bytes sent;
- malformed/orphaned bytes;
- interrupted partial messages;
- SysEx overflow;
- output errors and reconnects;
- bytes discarded during startup grace.

The GUI uses a bounded monitor queue. When the display falls behind, the
preview can skip lines. The CLI writes its monitor output to the terminal.
Leave monitoring off when measuring latency.

## Timing budget

At 31,250 baud with 8-N-1 framing, three bytes take 30 bit periods,
or 0.96 ms on the serial wire. Both Windows paths share this cost. At
115,200 baud the same message takes about 0.26 ms, which requires matching
firmware and CLI settings. Changing the Windows route leaves the baud rate
unchanged. The parser dispatches complete messages without a batching
timer. USB delivery, OS scheduling, output calls and receiver processing
also affect the time from a hand movement to an audible change.

The 1–5 ms end-to-end target on a normally loaded desktop is a test goal.
The [v0.4.0 Windows comparison](https://github.com/fantuz/OpenTheremin-Bridge/issues/4#issuecomment-7679456068)
used simulated input and measured from parser entry to a WinMM receive
callback in the same process. The built-in port had lower median latency
on that PC. The benchmark excludes serial transmission, USB and audio
processing. Use the [hardware measurement procedure](testing.md#latency-measurement)
to compare the full path under the same conditions.

## Platform backends

| Platform | MIDI API | Virtual endpoint strategy |
| --- | --- | --- |
| Windows, existing output | WinMM through `midir` | External destination such as a loopMIDI port |
| macOS | CoreMIDI | Bridge source or existing destination such as IAC |
| Linux | ALSA Sequencer | Bridge source or existing destination |
| Windows, built-in port | Windows MIDI Services | Temporary loopback pair with one WinMM-visible side |

The [Windows native host](windows-midi-services.md) owns the session, accepts one
UMP packet at a time and acknowledges each send. Existing WinMM destinations
continue to use `midir` directly.

## Robustness and security

- The crate forbids unsafe Rust in project code.
- Parser storage is bounded. Forwarding is synchronous.
- Port names and diagnostics are treated as display data, not command text.
- The bridge performs no network access during normal operation.
- Logs do not contain musical data unless monitoring is explicitly enabled.
- A future configuration file must use an explicit schema/version and atomic
  replacement.
