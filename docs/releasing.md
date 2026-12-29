# OpenTheremin Bridge releases

Each portable archive contains the desktop app, command-line tool, README,
licence, this guide, `BUILD-INFO.txt` and `DEPENDENCIES.txt`. Windows uses ZIP.
macOS and Linux use tar.gz to preserve executable permissions. Package names
include the version and target. The installers add a desktop launcher.

The apps run without installing Rust, Cargo, Java, or a separate GUI runtime.
They use the system's serial driver, native MIDI stack, and desktop graphics
libraries. The package metadata records the target, compatibility baseline,
dependencies and signing status. Windows packages are unsigned. The macOS
app is ad-hoc signed and is not notarized. The OS may show a prompt for a
downloaded package.
Use the repository's official release and check its checksum before running it.

## Upgrading to v0.5.2

Keep your firmware, baud rate and mappings. The CLI now remembers the
name of the first existing MIDI output it opens. If you rename that port,
restart Bridge with the new name. A retry waits for a unique, exact match.
On initial connection the CLI still accepts a unique partial match, so
check the displayed destination before playing. Blank serial and MIDI
selectors are rejected.

The desktop app already selects by exact name. The built-in virtual MIDI
source and the USB recovery timing are unchanged.

### Windows USB recovery introduced in v0.5.1

The Windows USB recovery change works in both the desktop app and CLI
and adds no new runtime dependencies. Select your numbered COM port to
use it. Keep the existing firmware, baud rate and MIDI mappings.
[Read the Windows test results](https://github.com/fantuz/OpenTheremin-Bridge/blob/v0.5.1/docs/windows-midi-services.md#usb-recovery-comparison).

## Phone companion

Bridge includes a self-contained instrument in the native packages.
Only this optional instrument requires a browser.

- Portable ZIP and tar.gz archives include `companion/phone-theremin.html`.
- Windows setup and Debian add an **OpenTheremin Bridge - Phone Theremin**
  launcher. On Linux the file is `/usr/share/opentheremin-bridge/phone-theremin.html`.
- The macOS disk image includes the HTML beside the app. A copy stays in
  `OpenTheremin Bridge.app/Contents/Resources` after you install the app.
- The CLI embeds the same page. Run `opentheremin-bridge companion` in a
  writable folder to get a new HTML file. No network listener is started.

For phone motion use the [HTTPS page](https://fantuz.github.io/OpenTheremin-Bridge/).
See [pairing instructions](https://github.com/fantuz/OpenTheremin-Bridge#phone-theremin).
Keep the public `gh-pages/index.html` in sync with the reviewed
`companion/phone-theremin.html` file. Release builds read the checked-out
source and never fetch a page over the network.

## Verify and start

Compare the SHA-256 of the downloaded installer or archive with the `.sha256` file in
its CI artifact or the corresponding line in the release's `SHA256SUMS`.
Substitute your downloaded archive name in the command for your platform.

| Platform | Command |
| --- | --- |
| Windows (PowerShell) | `Get-FileHash -Algorithm SHA256 "archive.zip"` |
| macOS | `shasum -a 256 "archive.tar.gz"` |
| Linux | `sha256sum "archive.tar.gz"` |

Extract the archive, open a terminal in the extracted directory, and try
`--version`, `--help` and `list` with the executable. The `list` command
displays available serial ports and MIDI destinations. A headless environment
can still list serial ports and report that MIDI outputs are unavailable.
On supported systems, `--virtual-midi` creates a source even when no existing
destinations are listed. Windows users can instead select an existing
WinMM output such as loopMIDI without the optional Microsoft API files.
Close any serial monitor or other bridge that owns the USB serial port.

The desktop app starts with its monitor off. Choose **Decoded** to see MIDI
messages and values, or **Hex** to see raw incoming serial bytes. Select the
mode before starting. The rolling preview can omit lines if traffic arrives
faster than the display can keep up. The forwarding count still reports
messages sent to the selected destination.

### Windows x64

**Already using loopMIDI?** Keep your existing port name and select it
as Bridge's MIDI output. Choose the same input in your receiving app.
[Compare both Windows routes](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/windows-midi-services.md) before switching.

The `x86_64-pc-windows-msvc` executables use the static MSVC runtime. CI checks
the CLI, GUI and native MIDI host for Redistributable imports and launches
the extracted executables on Windows Server 2025. Windows 11 with no Visual C++ Redistributable
is the separate clean-host validation target.

Run the Setup EXE for a per-user install with an **OpenTheremin Bridge** Start
menu entry. For portable use, extract the ZIP and open
`opentheremin-bridge-gui.exe` directly.

On a compatible Windows 11 25H2 or newer system, use the
[Windows MIDI guide](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/windows-midi-services.md)
to check service availability and set up Microsoft's optional runtime if
needed. Choose **Create virtual port — OpenTheremin MIDI** in Bridge,
start forwarding, then select only its input in the receiving app.
The setup helper runs only when you launch it. The optional Microsoft
preview DLL requires the Visual C++ v14 x64 runtime.

```powershell
.\opentheremin-bridge.exe run --serial COM11 --baud 31250 --virtual-midi
```

To use an existing port, connect the Theremin, confirm Windows assigns
a COM port and start a WinMM destination such as [loopMIDI](https://www.tobias-erichsen.de/software/loopmidi.html).
If no COM port appears, check the cable and the USB serial driver for your
adapter. If you have no port yet, create `Theremin OUT` in loopMIDI. Open
`opentheremin-bridge-gui.exe`, choose your serial port and MIDI output, then
select **Start bridge**. Use **Refresh ports** to pick up devices added after
launching. The desktop app uses 31,250 baud. When using the command line,
substitute the names shown by `list`. For a port named `loopMIDI Port`, use
`--midi-out "loopMIDI Port"` in place of `--midi-out "Theremin OUT"`.

```powershell
.\opentheremin-bridge.exe list
.\opentheremin-bridge.exe run --serial COM11 --baud 31250 --midi-out "Theremin OUT" --monitor decoded
```

Select that same loopMIDI port as the input in your receiving application.

### macOS Apple Silicon and Intel

Choose **Apple menu → About This Mac** to identify the right DMG or archive.

| About This Mac | Download |
| --- | --- |
| Chip shows Apple M-series | `aarch64-apple-darwin` (Apple Silicon) |
| Processor shows Intel | `x86_64-apple-darwin` (Intel) |

Both builds target macOS 14.0 or later. On native macOS 26 runners, CI checks
both executables for the correct architecture, ad-hoc signatures and system
dependencies. It launches the CLI and GUI from the extracted archive and the
app copied from the DMG. The app ships without Developer ID signing or Apple
notarization. Launch on macOS 14 and live MIDI routing still need testing.

Open the DMG, drag **OpenTheremin Bridge** into **Applications**, and open it
from Finder. From a portable archive, run `./opentheremin-bridge-gui` from the
extracted folder.

**Direct connection without IAC**. Choose the Theremin's `/dev/cu.` path and
**Create virtual port — OpenTheremin MIDI**. Click **Start bridge**, then
choose **OpenTheremin MIDI** as the input in the receiving app. Use **Decoded**
to confirm the channel and controller values. A virtual port carries all 16
MIDI channels. Bridge preserves the channel set in the firmware.

To keep an existing route through the optional
[IAC Driver](https://support.apple.com/en-ca/guide/audio-midi-setup/ams1013/mac),
use the following steps.

1. Open **Audio MIDI Setup → Window → Show MIDI Studio**. Double-click **IAC Driver**.
2. Check **Device is online**. Use an existing bus or add one with **+**.
   Make sure it has MIDI In and Out connectors, then click **Apply**.
3. In Bridge, click **Refresh ports**. Choose the Theremin's `/dev/cu.` path
   and the IAC bus. Choose **Decoded** if you want to see the incoming messages.
4. Select **Start bridge**. Select that same IAC bus as the **input** in
   the receiving app. Move your hand near each antenna to check both ends.

macOS can expose a callout path (`/dev/cu.`) and a dial-in path (`/dev/tty.`)
for one interface. With v0.2.2, choose the callout path explicitly if both
appear with the same suffix. Newer builds group the pair for discovery and
automatic selection. An explicit full dial-in path still works.

If the output menu stays empty, run this command for a DMG install.

```sh
"/Applications/OpenTheremin Bridge.app/Contents/MacOS/opentheremin-bridge" list
```

`MIDI outputs` followed by `(none)` means the scan completed with no destinations.
You can still create a source. If using IAC, check the bus is online and
click **Apply**. If the CLI shows the
bus but the GUI does not, refresh the GUI and record both results. A timeout
or `MIDI outputs unavailable` indicates a discovery error. Include the full
message and macOS version when reporting it.

From a portable archive, run the following in the extracted directory.

```sh
./opentheremin-bridge list
./opentheremin-bridge run --serial /dev/cu.usbserial-1234 --virtual-midi --monitor decoded
# Alternative for a configured IAC bus
./opentheremin-bridge run --serial /dev/cu.usbserial-1234 --baud 31250 --midi-out "IAC Driver Theremin" --monitor decoded
```

Use the serial device and destination name printed on your Mac. If the device
is missing, check that the USB data connection and the adapter's driver work.

### Linux x86-64

The `x86_64-unknown-linux-gnu` binary is built and launched on Ubuntu 22.04
and CI checks its glibc symbol requirements against the 2.35 baseline. The
archive expects the system dynamic loader, ALSA, libudev, and a desktop with
Wayland or X11 and OpenGL. Install the DEB using your package manager to
resolve its system library dependencies and add the application menu entry.

```sh
sudo apt install ./opentheremin-bridge_0.5.2_amd64.deb
```

The system must provide ALSA Sequencer access, normally through
`/dev/snd/seq`. If the serial port reports permission denied, check its device
permissions. On Ubuntu the device is often assigned to `dialout` and a group
change takes effect after signing out and back in. Use the bridge as your
normal user.

Launch **OpenTheremin Bridge** from the application menu, or run
`./opentheremin-bridge-gui` from the portable archive. Select the serial device
and **Create virtual port — OpenTheremin MIDI**. Start Bridge, then connect
your receiving app to this source. ALSA may also display the client name
and numeric address. You can still select an existing ALSA destination.

```sh
./opentheremin-bridge list
./opentheremin-bridge run --serial /dev/ttyUSB0 --virtual-midi --monitor decoded
```

Substitute your own serial path. To inspect Sequencer ports separately, use
`aconnect -l` from the optional `alsa-utils` package. If you already have a
destination, replace `--virtual-midi` with `--midi-out "Your ALSA destination"`.

## Build candidates and publish

1. Match the version in `Cargo.toml` and `Cargo.lock`. Run the
   [Release packages workflow](https://github.com/fantuz/OpenTheremin-Bridge/actions/workflows/release.yml)
   from a pull request or manually to generate review artifacts with locked
   dependencies and the four target toolchains.
2. For a release, use a `v<version>` tag that matches the Cargo package version
   exactly, including a SemVer prerelease suffix if present. Pushing the tag
   builds the archives and installers and stages them in a GitHub draft with
   `SHA256SUMS`. CI compares the uploaded asset names and GitHub-reported
   SHA-256 digests with the tested packages and manifest. Review the draft
   before publication.
3. Record clean-host launch evidence and a real 31,250-baud serial-to-MIDI
   run for each platform and archive hash before claiming live forwarding
   was verified on that build. State which release was tested, and list
   the remaining platform and OS checks in the release notes.
   See the [hardware test](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/testing.md)
   and [clean-Windows procedure](https://github.com/fantuz/OpenTheremin-Bridge/blob/main/docs/windows-packaging.md).

CI inspects dependencies, runs CLI startup and discovery checks, and opens and
closes the GUI on each packaging platform. `BUILD-INFO.txt` records both executable
hashes. The Ubuntu packaging job also installs the DEB through APT, launches
the installed GUI, and checks that purging removes the launcher and binaries.
Test desktop interactions, real serial input, MIDI
routing and clean desktop installation separately. Build metadata records the
tagged commit and toolchain. The locked dependency graph makes the build
repeatable, while different runner images or toolchain versions can produce
different hashes.
