# Windows 11 virtual MIDI input for Bridge

This experimental build creates **OpenTheremin MIDI** without installing a
driver or configuring loopMIDI. Use an existing WinMM output for performances
until [issue #4](https://github.com/fantuz/OpenTheremin-Bridge/issues/4)
has live receiver, restart and latency results. The stable Windows installer
and portable ZIP continue to use WinMM.

## Before testing

Use x64 Windows 11 25H2 (build 26200) or newer with current Windows updates,
the [Windows MIDI Service](https://microsoft.github.io/MIDI/kb/minimum-requirements/),
the Windows MIDI loopback transport and [full API mode](https://microsoft.github.io/MIDI/kb/how-to-change-api-mode/).
Full mode exposes the MIDI 1.0 input to WinMM apps. Bridge never switches API
mode, installs a driver or restarts the service. Close other MIDI programs
before testing device creation and removal on a new Windows build.

**Why the transport changed.** On one Windows 11 PC, the original RC2
virtual device delivered every message, then stalled Windows MIDI Service
when closed in both receiver orders. Microsoft documents a
[service lock during virtual device removal](https://github.com/microsoft/MIDI/blob/main/src/in-box/Inc/Feature_Servicing_MIDI2VirtualDeviceRemovalDeadlock.h#L11-L41).
The current preview uses a separate [Windows loopback transport](https://microsoft.github.io/MIDI/sdk-reference/Transports/Loopback/MidiLoopbackManager/).
It does not depend on the Windows virtual-device fix being active. Keep the
entire build together so the new host is used.

## Use the portable Windows preview

Extract the entire ZIP into a new writable directory. The window title and
both `--version` commands identify the candidate. Keep the stable installation
separate. The optional helper supports two independent checks.

| Command | What it checks |
| --- | --- |
| `./Get-MIDI-Preview.exe --check` | Checks the local files without using a MIDI service or downloading anything. Exit 0 means present, 2 means missing or incomplete, and 1 indicates another problem. |
| `./opentheremin-bridge.exe list` | Queries the API and MIDI service without creating a port. Look for **system** or **app-local preview** in the result. |

If Windows already supplies the API, skip the download. Otherwise run
`Get-MIDI-Preview.exe` and confirm the download when prompted. For an
offline machine, drag the original Microsoft Preview 15 NuGet package onto
the helper. It checks the size and SHA-256 before extraction and checks
each file before copying it. It never replaces a conflicting local file.
The helper uses the Windows .NET Framework. No development tools are
needed to run the ZIP.

## Build a private test folder

The optional host needs the Windows.Devices.Midi2 API. If the system provides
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

Keep the host and both Bridge executables together. Use a separate folder
when testing the system API alone. A missing host, missing runtime, unsupported
Windows version, disabled transport or failed diagnostic ping means the
virtual route is unavailable. Existing destinations remain selectable.

## Connect

1. Open `target/win11-preview/opentheremin-bridge-gui.exe`. Select the
   Theremin COM port and **Create virtual port — OpenTheremin MIDI**.
   The Windows GUI never selects the virtual route automatically.
2. Choose **Start bridge**. Wait for Windows to publish the input. Open or
   rescan the receiving app and choose **OpenTheremin MIDI** as its input.
   Keep any return route disabled.
3. Choose **Stop bridge** to disconnect. After restarting Bridge, refresh
   the receiving app and reselect the source if needed.

For the command line, replace COM11 with the serial port from `list`.

```powershell
./target/win11-preview/opentheremin-bridge.exe run --serial COM11 --baud 31250 --virtual-midi --monitor decoded
```

An optional name such as `--virtual-midi "Stage Left"` allows distinct sources.
Use a unique name of up to 31 UTF-16 units and 63 UTF-8 bytes without
backslashes or control characters. Use `--midi-out "loopMIDI Port"` to select
an existing destination explicitly. Bridge never reroutes messages silently.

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
  failed virtual route can be retried. A successful diagnostic confirms
  current responsiveness. It cannot predict the next disconnect or confirm
  whether Microsoft's phased fix is active.

## Verification

CI builds the isolated x64 host, checks static CRT imports and tests graceful
refusal on Windows Server. The preview ZIP includes the source for its
separate setup helper. CI verifies the versions, file list and extracted
checksums. The standard release workflow excludes the preview. Tests run
with both feature sets and simulate blocked or failed hosts over real pipes.
Windows Server cannot establish Windows 11 receiver compatibility.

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

Before promotion, verify MIDI-OX input and rekordbox Learn with a real
controller, including reconnect and app restart. Compare identical controller
streams at 31,250 baud via this route and loopMIDI. Record the Windows build,
receiver, load, sample count, losses, median, p95, p99 and worst latency for
each. Timing must use the same send and receiver boundaries for both routes.
