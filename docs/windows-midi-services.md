# Windows MIDI setup for OpenTheremin Bridge

**If your loopMIDI setup already works, you can keep it.** Bridge v0.5.1
supports two ways to get the same Theremin messages into a Windows app.
Use one route per Theremin. Both the installer and ZIP include the native
MIDI host. Neither route needs the Java serial converter.

[Set up loopMIDI](#use-loopmidi) · [Use the built-in port](#use-the-built-in-windows-port) · [Map your hands](#map-your-theremin) · [Compare performance](#performance-and-stability) · [Troubleshoot](#troubleshooting)

| What matters to you | [Existing loopMIDI port](#use-loopmidi) | [Built-in Windows MIDI port](#use-the-built-in-windows-port) |
| --- | --- | --- |
| Best fit | Keep an existing DJ setup or a port that stays visible between Bridge sessions | Let Bridge manage the port without starting another app |
| What must be running | Bridge and loopMIDI | Bridge and compatible Windows MIDI Services |
| Port name in the receiver | Your existing name, such as `loopMIDI Port` | `OpenTheremin MIDI` by default |
| When you stop Bridge | The port stays visible while loopMIDI runs. Theremin messages stop. | Bridge removes the port. Some receivers need a rescan on the next start. |
| If USB briefly disconnects | Bridge reconnects to the existing destination. Keep loopMIDI running. | Bridge keeps the port open during serial retries, so the receiver can stay subscribed. |

## Before you start

Connect the Theremin over USB. Close Arduino Serial Monitor and any other
program using the COM port. Select the board under **Theremin serial input**
in Bridge. The GUI expects 31,250 baud. Use **Monitor → Decoded** for the
first test. Wait for the board to finish starting before moving your hands.

For PowerShell, open the folder containing `opentheremin-bridge.exe` and run
`.\opentheremin-bridge.exe list`. Replace `COM11` in the examples with the
port shown for your board. The **MIDI outputs** list shows existing
destinations. **Virtual MIDI** reports the result of the Windows readiness check.

## Connect

Choose one of the following routes. If your receiving app scans for ports
only at startup, start Bridge first and then open the app.

### Use loopMIDI

1. Start [loopMIDI](https://www.tobias-erichsen.de/software/loopmidi.html).
   If you already have a port, keep its name. Otherwise enter a name such
   as `Theremin OUT` under **New port-name** and click **+**. Leave loopMIDI
   running. Closing its window normally leaves it in the system tray.
2. In Bridge choose **Refresh ports**. Under **MIDI output destination**,
   select the existing name, for example `loopMIDI Port`. You can ignore
   the optional Windows MIDI setup if you use this route.
3. Choose **Start bridge**. In MIDI-OX, open **Options → MIDI Devices**
   and select the same name under **MIDI Inputs**. In rekordbox, select
   that port as the input. Leave the matching output unselected.

```text
Theremin USB → Bridge → loopMIDI Port → MIDI-OX or rekordbox
```

**PowerShell example for `loopMIDI Port`**

```powershell
.\opentheremin-bridge.exe run --serial COM11 --baud 31250 --midi-out "loopMIDI Port" --monitor decoded
```

The GUI keeps your current selection on refresh when possible. Otherwise it
looks for `loopMIDI Port` first, then `Theremin OUT`. The CLI defaults to
`Theremin OUT` when neither output option is given. Specify `--midi-out`
explicitly in a shortcut or script to avoid surprises.

### Use the built-in Windows port

1. Under **MIDI output destination**, select **Create virtual port —
   OpenTheremin MIDI**. Bridge creates this port only when selected.
   Wait for **Windows MIDI ready**. If the option is unavailable,
   [check Windows MIDI](#check-windows-midi) or [use loopMIDI](#use-loopmidi).
2. Select **Start bridge**. Wait for **Connected** in the GUI or the
   `connected:` line in the CLI. Open or rescan the receiving app, then select
   **OpenTheremin MIDI** as its input. Windows also lists a matching
   output. Leave it unselected to avoid a return path.
3. When finished, use **Stop bridge** so Bridge can remove the port.
   If you start again, rescan or reselect the input as needed.

```text
Theremin USB → Bridge → Windows MIDI Services → OpenTheremin MIDI → MIDI-OX or rekordbox
```

```powershell
.\opentheremin-bridge.exe run --serial COM11 --baud 31250 --virtual-midi --monitor decoded
```

For a distinct input name use `--virtual-midi "Stage Left"`. Choose a name
of up to 31 UTF-16 units and 63 UTF-8 bytes without backslashes or control
characters. Avoid reusing the name of an existing loopMIDI port.

### Switch routes without losing your setup

Choose **Stop bridge** or press Ctrl+C. Keep the existing loopMIDI port
configured. Switch the output in Bridge, restart it and select the new
input in the receiver. Disable the previous input there. Some applications
associate mappings with a port name, so check your mappings before a set.
To switch back, repeat those steps with the original port name. There is
no need to reflash the controller, recalibrate it or uninstall loopMIDI.

Bridge never switches routes automatically. The CLI accepts either
`--midi-out` or `--virtual-midi` in a single run.

## Check Windows MIDI

The native port requires x64 [Windows 11 25H2 or later](https://microsoft.github.io/MIDI/kb/minimum-requirements/)
(build 26200 or newer), Windows MIDI Services in [full API mode](https://microsoft.github.io/MIDI/kb/how-to-change-api-mode/)
and the Windows MIDI loopback transport. Full mode exposes the MIDI 1.0
input to WinMM apps. Bridge does not change the API mode, install a driver
or restart the service.

Select **Create virtual port — OpenTheremin MIDI** and wait for the status
in the desktop app. Alternatively, open PowerShell in the Bridge directory
and run `.\opentheremin-bridge.exe list`. This probes Windows without creating
a virtual port.

| Result | Next step |
| --- | --- |
| **Windows MIDI ready** or **Virtual MIDI available** | [Start Bridge](#use-the-built-in-windows-port). Both `system` and `app-local preview` can supply the API. No download is needed. |
| Missing `Windows.Devices.Midi2` runtime | On an eligible Windows build, [set up the optional API files](#optional-microsoft-api-files). |
| Missing host | Reinstall Bridge or extract the entire ZIP to a fresh folder. |
| Unsupported Windows version, service timeout, disabled transport or wrong mode | Check Windows Update and the Windows MIDI Services settings. Choose an existing destination if the native route is unavailable. Downloading the API files alone cannot resolve these conditions. |

### Optional Microsoft API files

The optional Microsoft API is separate from Bridge. The base application
and existing WinMM destinations work without this download. Use the
[Windows ZIP](https://github.com/fantuz/OpenTheremin-Bridge/releases/download/v0.5.1/opentheremin-bridge-v0.5.1-x86_64-pc-windows-msvc.zip)
in a writable folder if you need a portable copy with the setup helper.

1. Close Bridge. In the same directory as the host, run
   `.\Get-MIDI-Preview.exe --check`. The check downloads nothing.
   Exit code 0 means the API is available, 2 means the preview files are
   missing or incomplete, and 1 indicates another problem.
2. If the API is missing, select **OpenTheremin Bridge - Optional MIDI Runtime**
   in the Start menu or run `.\Get-MIDI-Preview.exe` in the extracted ZIP
   folder. Approve the 106 MB Microsoft download by entering `Y`.
   For offline setup, drag
   the original [Microsoft Preview 15 package](https://github.com/microsoft/MIDI/releases/download/inbox-preview-15/Windows.Devices.Midi2.0.99.107-preview.15.nupkg)
   onto the helper instead. The helper verifies the package and both files,
   then adds `Windows.Devices.Midi2.dll` and `Windows.Devices.Midi2.pri` to
   its own folder. It refuses to overwrite conflicting files.
3. Reopen Bridge from that folder and check **Windows MIDI ready** or use
   `list` again. Each installed or extracted copy uses its own local files.

The helper uses Windows .NET Framework. The Microsoft preview DLL requires
the [Visual C++ v14 x64 Redistributable](https://aka.ms/vc14/vc_redist.x64.exe).
The stable Bridge download includes no Microsoft preview DLL or PRI.
Bridge preserves these two locally added files on upgrade and uninstall.
To remove them, close Bridge and delete only the two files added by the
helper from the Bridge folder. Leave the Windows system directory alone.

## Map your Theremin

The Theremin sets the MIDI channel, controller numbers and antenna
response. Bridge preserves the channel, CC number and value. The receiving
app decides what each gesture controls. With the default
[controller firmware settings](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/firmware-compatibility.md#runtime-configuration-boundary),
try this two-control mapping in a test session.

| Move one hand at a time | Expected in Decoded or MIDI-OX | Example assignment in a MIDI Learn app |
| --- | --- | --- |
| Near the volume loop | Channel 2, CC7 (`B1 07 vv`) | Effect amount or wet/dry mix |
| Near the pitch rod | Channel 2, CC18 (`B1 12 vv`) | Filter cutoff |

1. Keep one hand still. Move the other and watch the value change. In
   MIDI-OX the bytes are hexadecimal, so `12` means controller **18**.
   The final byte `vv` is the value, from `00` to `7F` (0–127).
   For example, `B1 12 40` means channel 2, CC18, value 64.
2. In rekordbox or another MIDI Learn app, choose a mappable continuous
   control, enable Learn and move just that hand. Finish the assignment
   before learning the other hand. Confirm that the two controls move
   independently. If an app offers range or inversion, adjust it there.
3. Sweep each hand slowly through its comfortable range. Check the lowest
   and highest values in **Decoded**. If the app moves through only part
   of its range, compare those values with the mapping limits in the app.
   If the channel or CC differs, check the board’s saved settings before
   changing routes. Switching ports leaves the firmware calibration,
   controller resolution and assignments on the board unchanged.

## Performance and stability

At 31,250 baud with 8-N-1 framing, each byte uses 10 serial bits. One
three-byte Control Change occupies **0.96 ms** on the serial wire. Two
full messages back to back occupy **1.92 ms**. Both routes share this
cost before the PC delivers anything to the receiving app.

Bridge forwards complete messages as it parses them. The default **1.5 s**
startup grace applies each time the serial port opens, including after a
USB reconnect. It lets the board reset and discards startup bytes. The GUI's
300 ms counter refresh does not pace the MIDI stream. Use **Decoded** to
check assignments. To reduce display work, stop Bridge, set **Monitor**
to **Off** and start again. Recheck the selected input before performing.

With loopMIDI, Bridge sends to an existing Windows MIDI output. With the
built-in port, a separate Bridge helper sends each packet to Windows MIDI
Services and acknowledges the send. The [v0.4.0 comparison](https://github.com/fantuz/OpenTheremin-Bridge/issues/4#issuecomment-7679456068)
timed delivery to a WinMM receiver starting at the Bridge parser. It used
simulated channel 2 CC7 and CC18 on one Windows 11 PC.

| Main test pattern | loopMIDI median | Built-in median |
| --- | ---: | ---: |
| One CC every 10 ms | 0.264 ms | 0.134 ms |
| One CC every 4 ms | 0.258 ms | 0.126 ms |
| Two CCs together every 4 ms | 0.303 ms | 0.122 ms |
| One CC every 1 ms | 0.147 ms | 0.076 ms |

For pairs, the clock started when both messages entered the parser together.
The second message includes the wait for the first dispatch. Compare routes
within each row. The fastest pattern kept the sender thread active, which
can affect Windows scheduling.

Across the main and repeat tests, each route delivered 23,000 timed messages
in order. Two loopMIDI messages took about 4.28 ms. Neither route exceeded
1 ms in the repeat. The cause of the two delays is unknown.

Try the built-in port first on a compatible PC. Keep loopMIDI if you need
a persistent port or prefer your existing mappings. For a live set, verify
delivery, reconnects and mappings with your own controller and app. This
test excluded the physical board, USB, DJ software and audio processing.
[Measure the full path under the same load](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/testing.md#latency-measurement)
before drawing conclusions about hand-to-effect response.

## Troubleshooting

**If Bridge counts messages but Windows receives none**, keep Bridge running.
In MIDI-OX, open **Options → MIDI Devices**, deselect **OpenTheremin MIDI**
under Inputs and click **OK**. Reopen the dialog and select that input again.
Leave the matching output unselected. Other receivers may need an input rescan.

Windows can list the native input before Bridge has connected. **Windows MIDI
ready** is the availability check. **Connected** means Bridge has opened
the MIDI sender and serial port. The sent counter records messages accepted
by the output. Only a receiver can confirm delivery.

In one Windows 11 trial with v0.4.0 and the V4 at 31,250 baud, a receiver
opened about 62 ms before the connection log and saw no data. Reopening the
same input delivered 633 messages without restarting the service or Bridge.
Three further runs that opened the first receiver 0.8 seconds after discovery
matched every complete message. Use **Connected** as the cue. These timings
are observations from one PC. Other systems may differ.

A final `truncated=1` on Stop can mean the next frame had only partly arrived.
Two raw captures ended on `B1`, the first byte of a channel 2 CC. Bridge
discarded the partial frame. If truncations increase during ongoing playback,
check the baud rate and the raw serial stream.

| What you see | What to check |
| --- | --- |
| No serial data | Check the COM port, 31,250 baud and Play mode. Close the old serial converter. After opening the port, wait for startup and move a hand. |
| No loopMIDI destination | Confirm the port exists and loopMIDI is running under your Windows account. Choose **Refresh ports**. A missing optional Windows API does not prevent this route. |
| No built-in input | Wait for **Connected** before rescanning inputs. If **Virtual port unavailable** appears, [check the requirement shown](#check-windows-midi). |
| Decoded messages but no response | The monitor shows parsed data. Check that the sent count rises, then select the matching input in MIDI-OX. A successful send confirms the output accepted a message. Only the receiver confirms delivery. |
| MIDI-OX works but the effect does not move | Check the selected input, channel and CC in the receiving app. Close MIDI-OX if the app cannot open the port, then try Learn again. |
| Repeated or doubled changes | Enable only the intended input and leave the matching output unselected. Look for a second mapping or a route that sends messages back to the same port. |
| No recovery after unplugging USB | If Windows assigned a different COM number, stop Bridge, refresh ports and select it. After a native port error, check the service, refresh and restart the route explicitly. |

## Operation and failure handling

- Bridge creates one temporary Windows MIDI loopback pair. It sends to
  side A, which is UMP-only. Windows presents side B to WinMM as both an
  input and an output. Select only the **input** in the receiving app.
  No separate loopMIDI installation or saved Windows configuration is needed.
- Endpoint IDs are stable for each name. Every creation gets a fresh
  association GUID. Bridge rejects a duplicate and removes only the pair
  created by that instance. WinMM port numbers can still change.
- The shared parser expands running status and separates interleaved real-time
  bytes before filtering. The Rust adapter encodes complete messages as MIDI
  1.0 UMP, System or SysEx7. The host acknowledges each packet after the
  Windows send succeeds. Only complete messages count as forwarded. Check
  the receiver separately for delivery.
- Serial loss releases tracked notes and sustain, drops partial frames and
  preserves the open source during USB retries. Host startup or send failure
  stops the native route without replaying messages or retrying a stuck
  service. Start again manually after checking Windows.
- A private pipe ties the host to the forwarding worker. Stop or worker exit
  closes the pipe. The host disconnects, closes the session, removes its
  pair by association and checks for both endpoint IDs to disappear.
  The parent bounds opening (4 seconds), each acknowledgment (500 ms)
  and shutdown (5 seconds). A startup timeout allows one second for
  cleanup. A watchdog bounds host lifetime after worker exit.
- Forcibly killing the native host itself can prevent cleanup. A temporary
  pair then lasts until removed or Windows MIDI Service restarts. Bridge
  leaves existing pairs alone. Avoid killing the helper. If a port stays
  present, close MIDI applications and save work before restarting Windows.
- After a normal close, Bridge checks the service with a fresh process.
  A timeout, host exit or failed cleanup is reported to the user. The GUI
  stays responsive during shutdown and requires **Refresh ports** before a
  failed virtual route can be retried. The diagnostic checks current service
  responsiveness. It cannot predict the next disconnect.

## Test coverage

| Route | Evidence | Checks for your setup |
| --- | --- | --- |
| loopMIDI | An [earlier Windows hardware test](https://github.com/fantuz/OpenTheremin-Bridge/pull/16#issuecomment-7656151258) used a physical Theremin and MIDI-OX with monitoring Off, Hex and Decoded. | Repeat on the exact v0.5.1 build with your receiving app. |
| Built-in Windows MIDI | [Bridge v0.5.1 and V4 v2.3.1](#released-bridge-and-firmware) delivered both controls to MIDI-OX and two WinMM listeners across a USB reconnect. See also the [earlier four trials](#usb-recovery-comparison). | Leave your input selected and check both controls again after USB returns. |
| Earlier MIDI-OX test | A [physical V4 on Windows 11](https://github.com/fantuz/OpenTheremin-Bridge/issues/4#issuecomment-7679943944) sent channel 2 CC7 and CC18 through Bridge v0.4.0. MIDI-OX and a second WinMM receiver both matched all 2,658 messages after USB reconnection without reselecting the input. | Check that both controls resume after reconnecting USB during playback. |

### Released Bridge and firmware

On 14 December 2026 we tested the checksum-verified [v0.5.1 Windows x64 ZIP](https://github.com/fantuz/OpenTheremin-Bridge/releases/tag/v0.5.1)
and the installed [v2.3.1 Audio + MIDI HEX](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI/releases/tag/v2.3.1)
on one physical V4. This was a separate trial from the PR comparison below.
We used the bundled CLI and MIDI host with the optional Microsoft API files,
DTR asserted and the default 1.5 s startup grace.

```powershell
.\opentheremin-bridge.exe run --serial COM11 --baud 31250 --virtual-midi --monitor decoded --stats-interval-s 3
```

MIDI-OX 7.0.2.372 opened only **OpenTheremin MIDI** for input and no outputs.
The operator swept each antenna, unplugged USB, reconnected the same socket and
repeated both sweeps. The native port stayed open without a service restart
or input reselection. The test did not route through loopMIDI.

| MIDI-OX on channel 2 | Before unplug | After USB returned |
| --- | ---: | ---: |
| Volume loop, CC7 | 4,242 | 2,005 |
| Pitch rod, CC18 | 1,677 | 787 |
| Total | 5,919 | 2,792 |

Excluding the first five seconds after reopening, CC7 still ranged from
0 to 98 and CC18 from 62 to 90. Two WinMM input handles in one test process
each received all **9,497** complete messages in order. MIDI-OX started
632 messages later and stopped 154 earlier. Its **8,711** events matched
that entire section of the decoded log byte for byte across the disconnect.

We timed COM11 availability, Bridge logs and the WinMM callbacks on one
host clock, polling ports about every 20 ms. COM11 was absent for **9.047 s**.
From its return, Bridge reopened it in **0.266 s** and the first CC7 and CC18
arrived in **1.891 s**. The 1.625 s after open includes startup grace. This
single recovery does not measure playing latency, analog audio, DIN delivery
or data generated while USB was absent. Normal shutdown removed the port.

#### Why the final count showed one incomplete message

All 62 periodic reports showed `truncated=0`, including after reconnection.
The shutdown summary reported `truncated=1`, zero invalid bytes and zero
output errors. All forwarded events in this test were three-byte CCs.
Of 28,495 serial bytes, three were discarded during startup and 28,491
formed complete events. That leaves **one byte**. The last live report
already had a one-byte difference. The remaining 609 ms added 36 bytes
and 12 complete CCs.

At a [session boundary](https://github.com/fantuz/OpenTheremin-Bridge/blob/v0.5.1/src/runtime.rs#L640-L642),
the [parser](https://github.com/fantuz/OpenTheremin-Bridge/blob/v0.5.1/src/parser.rs#L135-L146)
counts and clears pending data. We replayed the 9,497 decoded messages
through the released parser, resetting at the recorded disconnect after
message 6,551. We varied only the simulated bytes at the very end.

| Simulated ending | Complete messages | Truncated after reset |
| --- | ---: | ---: |
| No extra bytes | 9,497 | 0 |
| `B1` | 9,497 | 1 |
| `B1 07` | 9,497 | 1 |
| `B1 07 40` | 9,498 | 0 |

Stopping between bytes is the most likely explanation. Decoded monitoring
does not retain the actual trailing byte. There is no evidence of a missing
complete event between the parser and the listeners. If the counter rises
during uninterrupted playing, check the baud rate and capture raw serial
bytes before diagnosing the cause. The [stop test](https://github.com/fantuz/OpenTheremin-Bridge/blob/v0.5.1/src/runtime/session_tests.rs#L229-L245)
checks that a partial CC never reaches the MIDI output.

### USB recovery comparison

On 14 December 2026 we tested a physical OpenTheremin V4 on Windows 11
with the [PR #26 Windows package](https://github.com/fantuz/OpenTheremin-Bridge/actions/runs/49181784108)
first, then the [v0.5.0 portable release](https://github.com/fantuz/OpenTheremin-Bridge/releases/tag/v0.5.0).
The candidate used [commit `cef88e5`](https://github.com/fantuz/OpenTheremin-Bridge/commit/cef88e5f26c780b8f9ec3d928065c5d183400ac3)
before the v0.5.1 version change. Both CLIs reported 0.5.0.
The test verified the package checksums and used each package's own MIDI
host with the same optional Windows MIDI API files.

Both runs used the same USB socket, COM11 at 31,250 baud, DTR asserted,
the default 1.5 s startup grace and decoded monitoring. Two WinMM input
handles in one test process stayed subscribed to **OpenTheremin MIDI**
throughout each run. Only the switch between builds required closing
Bridge. Windows MIDI Service kept the same process ID throughout.

| Build | USB gap | Stable return to open | Stable return to first CC | First sighting to first CC |
| --- | ---: | ---: | ---: | ---: |
| PR #26, trial 1 | 21.687 s | 0.203 s | 1.828 s | 1.828 s |
| PR #26, trial 2 | 7.890 s | 0.407 s | 2.032 s | 2.469 s |
| v0.5.0, trial 1 | 5.813 s | 1.969 s | 3.594 s | 3.594 s |
| v0.5.0, trial 2 | 25.515 s | 2.297 s | 3.922 s | 4.484 s |

The monitor polled COM11 about every 20 ms and timestamped Bridge output
and both receivers on one host clock. Windows briefly listed the port and
dropped it again during both second trials. The early listings lasted
62 ms and 109 ms respectively. The USB gap runs from disappearance to
the final return before open. The last column includes those brief listings.

From stable return to the first CC, the mean fell from **3.758 s to
1.930 s** (48.6% shorter in these four trials). In both candidate trials
the port opened before the next scheduled retry, by about 0.91 s and
4.47 s. All four opens took another 1.625 s to deliver the first CC7
and CC18, including the usual controller reset time. The [extra inventory
checks](https://github.com/fantuz/OpenTheremin-Bridge/blob/v0.5.1/docs/architecture.md#windows-usb-recovery) leave that grace period intact.

| Build | CC7 per receiver | CC18 per receiver | Complete messages per receiver |
| --- | ---: | ---: | ---: |
| PR #26 | 26,815 | 12,208 | 39,023 |
| v0.5.0 | 9,886 | 3,232 | 13,118 |

Both receivers matched every complete decoded message in order. Antenna
sweeps confirmed both channel 2 controls after startup. Each build logged
zero invalid bytes and zero output errors. Each counted one partial frame
at Stop, up from zero in the last running sample. Neither receiver got a
partial message. Both temporary ports disappeared on clean shutdown.

The two builds had different run lengths, unplug durations and hand
movements. The message counts cannot establish throughput. Recovery time
depends on the driver and when the device returns during a retry wait.
This comparison covered one PC and two interruptions per build. It used
the PR build before final packaging. It excluded playing latency, data
emitted while USB was absent, loopMIDI, MIDI-OX, rekordbox and DIN.

### Live USB recovery in v0.5.0

On 14 December 2026, the [Windows x64 portable release](https://github.com/fantuz/OpenTheremin-Bridge/releases/tag/v0.5.0)
ran on Windows 11 with the optional Windows MIDI API files. The published
CLI and its MIDI host forwarded a physical V4 on COM11 at 31,250 baud
with DTR asserted. Two WinMM input handles in one test process stayed
open on **OpenTheremin MIDI** during one physical USB unplug and replug.
No one reselected the input or restarted Bridge or Windows MIDI Service.

Both receivers matched the 44,721 complete messages
in the decoded log byte for byte, including repeated values. Each received
3,144 CC7 and 550 CC18 messages on channel 2 after reconnection.
The comparison starts at the decoder. It cannot count data sent while
USB was absent.

| Milestone | Time relative to Windows reporting COM11 back |
| --- | ---: |
| Windows first reported COM11 missing | −34.719 s |
| Bridge started its last five-second retry wait | −1.937 s |
| Windows reported COM11 present | 0 s |
| Next retry due | +3.063 s |
| Bridge logged a successful open | +3.078 s |
| Both receivers saw new CC7 and CC18 events | +4.703 s |

The test used a shared host clock and polled for COM11 about every 50 ms.
A listed port may still be opening in the driver. Eleven retry notices
belong to this one interruption. The retry schedule explains about
3.06 s of the wait. Another 1.625 s elapsed between opening and the first
received CC, including the default 1.5 s reset grace. Leave that grace
enabled so boot bytes can drain. This timing measures USB recovery only.

Bridge counted zero invalid bytes and zero output errors. It discarded
four startup bytes across both connections. The final statistics showed
one truncated frame at Stop, up from zero in the last running sample.
Neither receiver saw a partial message. The CLI exited successfully and
the temporary port disappeared. This run covered the built-in Windows
route only. It did not exercise a clean Windows installation, loopMIDI,
MIDI-OX, rekordbox, audio or the DIN connector.

### Earlier Windows tests

The maintainer [reported successful rekordbox testing](https://github.com/fantuz/OpenTheremin-Bridge/issues/4#issuecomment-7680422577)
on a second PC, covering MIDI Learn for CC7 and CC18 and USB reconnection.

In the MIDI-OX test, the first message reached WinMM about 1.94 seconds
after Windows redetected COM11, including the startup grace period. A
separate stop and restart recreated the port and delivered both controls
to WinMM. The [hardware report](https://github.com/fantuz/OpenTheremin-Bridge/issues/4#issuecomment-7679943944)
details a partial serial message at shutdown in that separate run.

The [v0.4.0 lifecycle test](https://github.com/fantuz/OpenTheremin-Bridge/issues/4#issuecomment-7678999151)
used simulated serial input. A WinMM receiver matched all 750 expected
messages over 30 cycles without a service restart. The
[latency comparison](#performance-and-stability) also used simulated input.
Neither test measured hand-to-effect response in rekordbox.

The [earlier RC2 test](https://github.com/fantuz/OpenTheremin-Bridge/issues/4#issuecomment-7677718227)
found that the previous virtual-device implementation stalled Windows MIDI
Service on shutdown. Microsoft describes a
[service lock during virtual device removal](https://github.com/microsoft/MIDI/blob/main/src/in-box/Inc/Feature_Servicing_MIDI2VirtualDeviceRemovalDeadlock.h#L11-L41).
Since v0.4.0, Bridge has used the separate [temporary loopback API](https://microsoft.github.io/MIDI/sdk-reference/Transports/Loopback/MidiLoopbackManager/).

CI checks the native executables and the unsupported Windows Server path.
Tests also simulate delayed startup, failed hosts and shutdown timeouts.
Live Windows MIDI tests require a supported Windows 11 client.

## Physical controller checks

Connect a Theremin running [controller firmware v2.3.1](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI/releases/tag/v2.3.1)
at 31,250 baud. Confirm CC7 and CC18 in MIDI-OX with the default channel 2
settings, then verify rekordbox MIDI Learn. Disconnect and reconnect USB
while Bridge runs, and check that events resume on the same port. Stop
Bridge and check the expected port lifetime for your route. Restart Bridge
and confirm delivery resumes. Record the Windows build, route, receiver
and results when [reporting a problem](https://github.com/fantuz/OpenTheremin-Bridge/issues/new).

For latency comparisons, replay the same controller stream at 31,250 baud
through each route under the same load. Record sample counts, lost events,
median, p95, p99 and worst latency. Use identical timing boundaries for the
native port and loopMIDI.

## Build from source

The Windows host needs the Windows.Devices.Midi2 API. If the system provides
it, omit `-WithPreviewRuntime`. Otherwise the switch below stages the x64
[Microsoft preview](https://github.com/microsoft/MIDI/releases/tag/inbox-preview-15)
next to the host for local evaluation. The script checks the package SHA-256.
The preview DLL imports the Visual C++ v14 runtime even though both Bridge
executables and the host use the static CRT. Keep the DLL and PRI local.
Review [Microsoft's preview distribution terms](https://github.com/microsoft/MIDI/releases/tag/inbox-preview-11#developer-go-live-agreement)
before considering distribution. CI and release packages exclude those files.

From the repository root in x64 PowerShell, with Rust MSVC, Visual Studio
2022 C++ Build Tools and Windows SDK 10.0.26100 or newer installed, run

```powershell
cargo build --locked --release --features gui,windows-midi-services
./scripts/build-windows-midi.ps1 -OutputDir target/win11-preview -WithPreviewRuntime
Copy-Item target/release/opentheremin-bridge*.exe target/win11-preview/
./target/win11-preview/opentheremin-bridge.exe list
```

## Repeat the Windows tests

On a compatible client, after building the folder above, run the opt-in test
with other MIDI apps closed. It touches only its new source and a WinMM
listener. The serial stream is simulated. The test executable must sit next
to the host so it uses the same discovery rules as Bridge.

```powershell
$artifacts = cargo test --locked --lib --all-features --no-run --message-format=json |
    ForEach-Object { ConvertFrom-Json $_ } |
    Where-Object { $_.reason -eq 'compiler-artifact' -and $_.executable }
if ($LASTEXITCODE -or @($artifacts).Count -ne 1) { throw 'Expected one library test binary' }
Copy-Item $artifacts.executable target/win11-preview/test-win.exe
./target/win11-preview/test-win.exe --ignored --exact runtime::virtual_midi::virtual_source_survives_serial_reconnect --nocapture
if ($LASTEXITCODE) { throw 'Loopback failed' }
./target/win11-preview/test-win.exe --ignored --exact runtime::virtual_midi::windows_virtual_port_reopens_after_shutdown --nocapture
if ($LASTEXITCODE) { throw 'Repeated close and reopen failed' }
```

The receiver checks every byte of 23 forwarded messages plus note and sustain
cleanup, including CC7, CC18, channel pressure, timing clock, running status
and all 16 channels. The second test cycles the same name six times.
Three cycles disconnect the receiver first and three keep it open until
the host exits. Each checks for extra messages, service responsiveness
and disappearance of the WinMM input. Check worker exit and physical
USB hotplug separately.
