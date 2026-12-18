# Contributing

Start with the [engineering agreement](docs/development-practices.md) for serial
framing, MIDI delivery and disconnect recovery. Coding agents also read
[AGENTS.md](AGENTS.md).

OpenTheremin Bridge is intentionally conservative at the serial/MIDI boundary.
Changes should be small, testable and explicit about which platform/backend
they affect.

## Development workflow

1. Create a focused branch and keep unrelated formatting out of the change.
2. Add tests before or with parser, reconnect and port-selection changes.
3. Run formatting, Clippy, tests and a release build.
4. Document observable command-line or compatibility changes.
5. Include hardware evidence when claiming a device or platform is supported.

Required commands:

```text
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
cargo build --release
```

On Windows x64, also verify the release import table:

```powershell
./scripts/verify-windows-static-crt.ps1 -Binary target/release/opentheremin-bridge.exe
./scripts/smoke-windows-release.ps1 -Binary target/release/opentheremin-bridge.exe -ChecksumFile target/release/opentheremin-bridge.exe.sha256
```

Changes to `.cargo/config.toml`, native dependencies, target triples or release
packaging must explain whether the portable executable still avoids the Visual
C++ Redistributable and must include the dependency-check output.

## Parser rules

Do not assume every MIDI message is three bytes. Tests must cover running
status, realtime interleaving, two-byte channel messages, System Common and
bounded SysEx. New input buffers and queues require a documented upper bound.

Do not replace malformed input with guessed MIDI. Count it, resynchronise at a
defined boundary, and make the diagnostic observable.

## Dependencies

Prefer maintained dependencies with an explicit permissive or compatible
open-source licence. Explain a new dependency in the pull request and avoid
adding a GUI/runtime framework for functionality available in the standard
library or existing transport crates.

## Platform support

Code compiling on an OS is not enough to claim support. Provide endpoint,
hotplug and hardware evidence following [`docs/testing.md`](docs/testing.md).
