# OpenTheremin Bridge engineering practices

This agreement applies to contributors, maintainers and coding agents. Use it for
planning and review. Record any exception, its reason, the risk and how to verify
the alternative in the PR.

## Project profile

The desktop and command-line apps forward one-way serial MIDI from an
OpenTheremin V4 to a selected native MIDI output. Keep the contract small.
The board owns calibration and saved assignments. The receiver owns mappings.
Bridge has no handshake to discover them. Preserve channel, controller and
value even when a saved configuration differs from fresh CC7/CC18 defaults.
See [architecture](architecture.md) and [firmware compatibility](firmware-compatibility.md).

- [Parse incrementally](../src/parser.rs) across arbitrary read boundaries.
  Exercise two-byte messages, running status, interleaved realtime, System
  Common and bounded SysEx. Count malformed, filtered and dropped input
  separately. Recover from oversized SysEx on its terminator or a fresh
  non-realtime status. Never fabricate a missing data byte.
- [Resolve ports](../src/ports.rs) without guessing. Reject ambiguous devices.
  `COM11` must never select `COM110`. One physical macOS device can have
  callout and dial-in paths. Keep serial selection independent of MIDI output.
  Never silently switch destinations on failure.
- Keep 31,250 baud, explicit DTR policy and the default 1.5-second startup
  drain aligned across CLI and GUI. Opening a port can reset the board.
  Inventory polling must leave serial handles and DTR alone.
- On disconnect or Stop, release outstanding notes and sustain on the
  original output where possible. Count cleanup errors. Clear partial parser
  state and discard stale data. Preserve working virtual sources through
  serial retries so subscribers can stay connected. Bound retry delays and
  terminate and reap stalled discovery children.

## Checks for this project

Use Rust 1.85 or newer with rustfmt and Clippy. On Linux install the native
ALSA, udev and GUI development packages listed in [CI](../.github/workflows/ci.yml).
Start at the repository root with the property tests for parser changes.
Complete the [contributor checks](../CONTRIBUTING.md) for code changes.

```sh
cargo test --locked --test parser_properties
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets --all-features
cargo build --locked --release --all-features
```

Use `bash scripts/test-alsa.sh` for Linux Sequencer loopback. Retain
Windows static CRT checks and test both native virtual output and an
existing destination when changing routing. For the phone companion use
the Node 24 and Playwright setup in CI and `node scripts/test-companion.cjs`.
Keep the embedded, packaged and published page aligned.

## Evidence and delivery

For intentional wire changes update the [fixtures](../tests/fixtures/README.md),
producer revision, expected bytes and [UART comparison](../.github/workflows/firmware-contract.yml)
together. Compare released firmware and moving firmware main separately.
Run [disconnect tests](testing.md) with a held note, sustain and a partial
message. Record expected and received counts, duplicates, cleanup failures
and time from port return to first valid control. Distinguish scripted
input with a real MIDI receiver from a physical V4 session.

Match Cargo manifest, lockfile and release tag. Verify the
[draft packages](releasing.md) and checksums before publication.
Record clean-host startup separately from live forwarding. For each live
claim identify the HEX and executable hashes, OS, driver, backend, DTR,
baud and receiving application.

## From a request to a review

1. Check the existing issue, open PRs, local changes and current `main`.
   Name the affected boundary, expected result and recovery plan. Protect
   unfinished edits. Reproduce a defect with the smallest shareable fixture
   and keep a regression that fails on the previous behavior.
2. Use one focused branch and PR per requested change in this repository.
   Keep an integrated request in reviewable commits. Reuse an existing PR
   when asked. Preserve history and never push directly to `main`.
3. Run the focused tests, relevant lint and `git diff --check`. When remote
   work is authorized, commit and push the first coherent tested change
   and open a draft PR. Save the branch, URL and exact head SHA. If blocked,
   retain a local patch or bundle and explain what prevented the push.
4. Keep related issues current within the agreed scope. Record what is fixed,
   outstanding criteria and a follow-up owner or issue. Close only after
   merge and verified acceptance, with authorization. Keep a partial fix open
   or link the explicitly agreed narrower follow-up.

## Safe changes and useful measurements

- Arrange private reporting with the maintainer. Keep unresolved exploit details,
  reproductions, credentials, private inputs and identifying logs out of
  public reports. Use synthetic or approved fixtures, record provenance
   and review license terms before redistribution. Add a boundary regression
   for security fixes and keep sensitive reproductions private.
- Bound individual inputs and total queued or concurrent work. Reserve
  capacity before allocating. Test the limit and one over, a timeout,
  cancellation and failure. Confirm resources return to baseline, including
  workers, file handles, temporary files and reservations.
- Compare a retained release or commit on the same fixture, toolchain and
  hardware. Record workload, duration, warm-up, median and tail or range,
  failures and correctness alongside speed. Use small local probes and
  reproducible CI runs for broad comparisons. Retain sanitized raw results.
- Keep user-facing defaults, examples, errors, recovery and support claims
  aligned with the behavior. For interface changes check keyboard access,
  narrow layouts and unavailable or stale state.

## Review and release gates

- Use GitHub Actions for the broader matrix. Check that each required job
  covers the current head or its current proposed merge with the target.
  After a branch update, recheck the revision, results and review threads.
  Require passing results before merge. Explain missing, skipped or blocked
  checks. Diagnose failures before retrying only affected jobs. Keep the
  original failure and the retest. Batch related changes before expensive
  platform builds, especially on scarce macOS runners.
- For guidance-only edits, check links, examples, entry points and the PR
  template. The [guidance check](../.github/workflows/practice-links.yml)
  checks those files for structure and local references. Reviewers verify
  the substance. An editorial change grants no new product qualification.
- Review the complete diff against the current base. Resolve unexpected
  deletions, dependency changes and conflicts. Preserve both histories
  when supported. After an authorized merge compare the landed tree and
  intended changes against the reviewed revision and any intervening work.
- Merge, version, tag and publish only within the request and after the
  applicable gates pass. Check automatic release triggers first. Use
  least-privilege jobs and immutable action revisions. Tie verified artifacts
  to the tag commit, check published hashes and install or upgrade on the
  claimed targets. Preserve existing published bytes and report gaps.

## Evidence to leave behind

Record the tested SHA, environment, command or fixture, expected result,
actual result and remaining limits. Distinguish review, automated tests,
replay, packaged execution and real operation. A sustained-load claim
needs a duration, workload and failure criteria. Mark unrun checks
**NOT RUN** with a reason. Link the issue, CI result or sanitized record.

### Example acceptance test

Disconnect between two bytes while a note is held. Record the cleanup sent to the
old port, stale bytes discarded and time to first complete message on reconnect.
