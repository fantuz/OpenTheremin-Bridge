# Windows packaging and C runtime policy

## Portability goal

The Windows 11 x64 installer and portable ZIP include the GUI, CLI, native
MIDI host and optional setup helper. The three native executables use
the static MSVC runtime. Existing WinMM outputs work without installing
the Microsoft preview API. Serial hardware still needs a working driver.

The helper uses Windows .NET Framework. It runs only on request.
The separate Microsoft preview DLL needs the Visual C++ v14 x64 runtime.
Neither the installer nor the archive bundles that DLL or its PRI.
See the [Windows MIDI guide](windows-midi-services.md) for service
requirements, the optional download and the existing-port fallback.

Windows 10 and Windows 11 contain the Universal C Runtime as an operating-system
component. They do not guarantee the compiler-specific `VCRUNTIME140.dll` on a
clean installation. That DLL is commonly present because another application,
game launcher, OEM utility or development tool installed the shared Visual C++
v14 Redistributable, but a portable release must not rely on that history.

## Build decision

The `x86_64-pc-windows-msvc` target enables Rust's `crt-static` target feature
in [`.cargo/config.toml`](../.cargo/config.toml). This embeds the applicable C
runtime code into the executable rather than importing the Visual C++ runtime
DLLs. Other targets retain their toolchain defaults.

Static CRT linkage is a packaging choice, not a performance optimization. It
trades a somewhat larger executable and central runtime servicing for a single
self-contained artifact. When Microsoft or Rust ships runtime security or
reliability fixes, maintainers must rebuild and redistribute the executable;
updating a machine-wide Redistributable cannot patch code already linked into
an old binary.

## Enforcement

[`scripts/verify-windows-static-crt.ps1`](../scripts/verify-windows-static-crt.ps1)
uses the Visual C++ toolchain's `dumpbin.exe` to inspect the final PE dependency
table. CI rejects versioned `VCRUNTIME`, `MSVCP`, `MSVCR`, `CONCRT`, `VCOMP`,
`VCCORLIB`, `VCAMP`, MFC/MFCM and ATL runtime imports and refuses to pass when
it cannot parse any dependencies. Versioned matching avoids confusing Windows
system DLLs such as `MFCORE.DLL` and `MSVCP_WIN.DLL` with redistributable
families. The script self-checks representative policy examples and accepts an
explicit `-Dumpbin` path for unusual Visual Studio layouts.

CI then runs the candidate from a fresh temporary path containing spaces with
only Windows system directories on `PATH`, records its SHA-256 and uploads the
EXE, checksum, Cargo manifest and lockfile, verification scripts, and packaging
notes as a short-lived artifact. This makes the repeatable build and inspection
evidence available for review without turning every pull request into a public
release.

The check intentionally allows ordinary Windows system DLLs. It also cannot
prove that a future plugin or separately shipped DLL is self-contained, so
every binary in a release archive needs its own dependency review.

## Release evidence

A Windows release or pull request that changes the build must record:

- Rust, Cargo and MSVC tool versions;
- target triple and locked dependency hash;
- complete `dumpbin /DEPENDENTS` output;
- executable and archive sizes and SHA-256 values;
- checksum-verified extraction and CLI smoke results;
- clean Windows 11 VM or Sandbox result without the Redistributable; and
- COM/CH340 to MIDI hardware evidence for the exact executable hash.

Before calling a VM or Sandbox result a "no Redistributable" test, record both
the installed-app state and the relevant system files. On Windows x64, check
the 64-bit uninstall registry for a Microsoft Visual C++ Redistributable and
record whether `%SystemRoot%\System32\VCRUNTIME140.dll` or `MSVCP140.dll`
exists. If any is present, the launch is still a useful smoke test but is not
evidence for the clean-host gate. Provision a fresh controlled image instead
of deleting shared runtime files from an existing Windows installation.

The earlier dynamically linked RC remains valid evidence for its own SHA-256,
but it cannot validate a static candidate because linkage changes the machine
code and dependency surface.

## Alternatives considered

Central installation of the latest Microsoft Visual C++ v14 Redistributable is
Microsoft's preferred dynamically linked deployment model and receives shared
servicing. It remains appropriate for an installer-based distribution.

Application-local copies of runtime DLLs are supported in some scenarios but
are not used here: they create multiple artifacts, transfer servicing to this
project and can accidentally retain stale copies. Runtime DLLs must never be
downloaded from unofficial DLL sites or copied from an arbitrary machine.
