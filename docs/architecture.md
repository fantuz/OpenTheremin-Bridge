# Architecture

## Goals

OpenTheremin Bridge must preserve a MIDI 1.0 byte stream from a serial device,
publish validated messages to a selected native MIDI destination, reconnect
predictably, and explain every dropped or malformed byte through bounded
counters. The controller path must remain useful at 31,250 baud without a Java
runtime.

The initial release is intentionally one-way. MIDI-to-serial, a graphical user
interface, and a bundled Windows virtual MIDI driver are not release blockers.

## Data path

```text
OpenTheremin ATmega328P
        |
        | 31,250 baud, 8-N-1
        v
CH340 USB serial / COM port
        |
        v
fixed-size serial read -> MIDI stream parser -> selected MIDI output
                                                  |
                                                  v
                               loopMIDI -> MIDI-OX / rekordbox
```

The worker opens the serial handle for each session. An existing MIDI
destination is also reopened per session. A virtual MIDI source belongs to
the worker across serial sessions so subscribers keep their connections.
The session reads from `std::io::Read` and sends complete messages through
`MidiSink`. The native backend opens `serialport` and `midir` devices. Tests
substitute scripted endpoints and a simulated clock in the same session loop.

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

The OpenTheremin strict profile can additionally flag messages outside the
configured Note, CC, Pitch Bend and panic families, but the generic parser
remains standards-aware. Strict validation is diagnostic; it must not invent or
rewrite controller values.

## Reconnection and identity

Each attempt resolves the serial input and any existing destination. Explicit selections use
case-insensitive exact names before unique substrings; `auto` accepts exactly
one CH340-like serial candidate and refuses to guess otherwise. A renamed COM
port must be selected again. A disconnect closes the old handle, resets partial
parser state and enters bounded exponential backoff. Once a session has opened,
the next disconnect restarts at the short backoff. Reconnection never replays
an incomplete message.

`MidiTarget::Virtual` publishes a native source with `midir` and skips
destination lookup. It is distinct from an existing endpoint even if their
names match. The CLI defaults to the existing `Theremin OUT` destination for
compatibility. The GUI offers a source after successful MIDI discovery.
On serial loss, cleanup goes to the same subscribers, then the parser and
note state reset. A failed MIDI send, including during cleanup, invalidates
the source. The next attempt creates a new one. On Stop the worker drops it.
No subscriber count is available from this send path.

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
Closing the GUI gives the worker up to 750 ms to stop before forced termination.

## Backpressure

Normal OpenTheremin traffic is far below desktop processing capacity. The MVP
has no application queue: it parses a fixed 256-byte read buffer and sends each
complete message synchronously. This keeps application memory bounded and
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

Hex and decoded-message logging are opt-in and are not rate-limited. They are
for diagnosis, not latency measurements or performance use.

## Timing budget

A serial character uses ten bits including start and stop. At 31,250 baud, a
three-byte message occupies approximately 0.96 ms on the wire; at 115,200 it
occupies approximately 0.26 ms. These figures exclude USB packetisation, OS
scheduling and the destination application.

The bridge should dispatch a complete message without an artificial batching
delay. A target of 1–5 ms end-to-end on a normally loaded desktop is a test
objective, not a universal guarantee. Release evidence must report median and
tail latency measured on real hardware.

## Platform backends

| Platform | MIDI API | Virtual endpoint strategy |
| --- | --- | --- |
| Windows baseline | WinMM through `midir` | User supplies loopMIDI endpoint |
| macOS | CoreMIDI | Bridge source or existing destination such as IAC |
| Linux | ALSA Sequencer | Bridge source or existing destination |
| Windows 11 experimental | Windows MIDI Services | Explicit app-owned virtual source with WinMM input |

The [Windows MIDI Services build](windows-midi-services.md) implements the
same sink interface. Its optional host owns the Windows session, accepts one
UMP packet at a time and acknowledges each send. Existing WinMM destinations
continue to use `midir` directly.

## Robustness and security

- The crate forbids unsafe Rust in project code.
- All parser-owned variable input is bounded; the MVP creates no application queue.
- Port names and diagnostics are treated as display data, not command text.
- The bridge performs no network access during normal operation.
- Logs do not contain musical data unless monitoring is explicitly enabled.
- A future configuration file must use an explicit schema/version and atomic
  replacement.
