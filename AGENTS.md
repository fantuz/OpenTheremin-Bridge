# OpenTheremin Bridge instructions for coding agents

Before editing, read [the engineering agreement](docs/development-practices.md),
[CONTRIBUTING.md](CONTRIBUTING.md) and the specific guide for the code being
changed. Check for local instructions in the affected directory.

- Read [firmware compatibility](docs/firmware-compatibility.md). Preserve
  variable-length MIDI, 31,250 baud support and explicit output identity.
  Inventory must never open a serial port or reset a board.
- Exercise fragmented input, held notes, sustain, unplug and reconnect. Keep
  retries bounded, clear stale parser state and verify cleanup on the original
  destination.

## Working branch and verification

- Preserve user edits and data. Branch from the current `main` for new work. Reuse
  the requested PR and keep unrelated changes out.
- Once focused checks pass, checkpoint authorized repository work in a draft PR.
  Report branch, PR, head SHA and checks. Keep local-only or review-only work
  within the requested scope.
- Prove the failure case and recovery. Run focused tests and lint locally, follow
  CI for the current revision and distinguish blocked, skipped and verified
  results.
- Update documentation with behavior changes. Merge, publish, tag, bump versions,
  close issues or change repository settings only when authorized by the current
  request.
