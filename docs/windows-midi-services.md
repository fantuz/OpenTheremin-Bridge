# Windows 11 virtual MIDI input for Bridge

Bridge v0.4.0 can create **OpenTheremin MIDI** directly on compatible Windows
11 PCs. Select it as **input only** in your receiving app. Both the Windows
installer and portable ZIP include the MIDI host. Keep the host, GUI and CLI
together. A working [loopMIDI](https://www.tobias-erichsen.de/software/loopmidi.html)
or other WinMM destination remains an option on every supported Windows PC.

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
| **Windows MIDI ready** or **Virtual MIDI available** | [Start Bridge](#connect). Both `system` and `app-local preview` can supply the API. No download is needed. |
| Missing `Windows.Devices.Midi2` runtime | On an eligible Windows build, [set up the optional API files](#optional-microsoft-api-files). |
| Missing host | Reinstall Bridge or extract the entire ZIP to a fresh folder. |
| Unsupported Windows version, service timeout, disabled transport or wrong mode | Check Windows Update and the Windows MIDI Services settings. Choose an existing destination if the native route is unavailable. Downloading the API files alone cannot resolve these conditions. |

### Optional Microsoft API files

The optional Microsoft API is separate from Bridge. The base application
and existing WinMM destinations work without this download. Use the
[Windows ZIP](https://github.com/fantuz/OpenTheremin-Bridge/releases/download/v0.4.0/opentheremin-bridge-v0.4.0-x86_64-pc-windows-msvc.zip)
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

## Connect

1. Open **OpenTheremin Bridge** or `opentheremin-bridge-gui.exe`. Select the
   Theremin COM port and **Create virtual port — OpenTheremin MIDI**.
   The Windows GUI never selects the virtual route automatically.
2. Choose **Start bridge**. Wait for Windows to publish the input. Open or
   rescan the receiving app and choose **OpenTheremin MIDI** as its input.
   Leave the matching output unselected. Keep any return route disabled.
3. Choose **Stop bridge** to disconnect. After restarting Bridge, refresh
   the receiving app and reselect the source if needed.

From the Bridge directory, replace COM11 with the serial port from `list`.

```powershell
./opentheremin-bridge.exe run --serial COM11 --baud 31250 --virtual-midi --monitor decoded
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

## Test coverage

The [Windows 11 verification report](https://github.com/fantuz/OpenTheremin-Bridge/issues/4#issuecomment-7678093845)
covers 30 cycles on the local development build and 30 on its CI-built host
using simulated serial input and a real WinMM receiver. All 1,500 expected
messages arrived. Both receiver shutdown orders passed without restarting
Windows MIDI Service. This test used Windows 11 26H2 build 26300.10251,
full mode, the app-local Microsoft Preview 15 API and loopback transport
1.0.16.1. Physical Theremin, MIDI-OX and rekordbox tests are still pending
for the native Windows route.

The earlier virtual-device implementation stalled Windows MIDI Service when
the device closed on this PC. Microsoft describes a
[service lock during virtual device removal](https://github.com/microsoft/MIDI/blob/main/src/in-box/Inc/Feature_Servicing_MIDI2VirtualDeviceRemovalDeadlock.h#L11-L41).
Bridge v0.4.0 uses the separate [temporary loopback API](https://microsoft.github.io/MIDI/sdk-reference/Transports/Loopback/MidiLoopbackManager/).

CI checks the native executables and the unsupported Windows Server path.
Tests also simulate delayed startup, failed hosts and shutdown timeouts.
Live Windows MIDI tests require a supported Windows 11 client.

## Physical controller checks

Connect a Theremin running [controller firmware v2.2.0](https://github.com/fantuznet/OpenTheremin_V4_with_MIDI/releases/tag/v2.2.0)
at 31,250 baud. Confirm CC7 and CC18 in MIDI-OX with the default channel 2
settings, then verify rekordbox MIDI Learn. Disconnect and reconnect USB
while Bridge runs, and check that events resume on the same port. Stop
Bridge, confirm the input disappears and start again. Record the Windows
build, API source, receiver and results in [issue #4](https://github.com/fantuz/OpenTheremin-Bridge/issues/4).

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
