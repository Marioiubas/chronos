---
title: "2026-12-14 — R9: snapshots and log compaction in Rust"
type: journal
status: verified
created: 2026-12-14
updated: 2026-12-14
tags: [chronos]
---

# 2026-12-14 — R9: snapshots and log compaction in Rust

## Intent

The owner agreed to continue with R9
([ADR-0041](../05-decisions/0041-rust-port.md)): snapshots and log compaction
(v1.9, [ADR-0020](../05-decisions/0020-snapshots-and-log-compaction.md)). The
parity targets are the `catch-up` demo's two whole-snapshot fixtures:
`catch-up.trace` (no snapshots) and `catch-up-snapshot8.trace`
(`snapshot=8`). The other catch-up fixtures use chunks, the anchor, a key per
write, or a bandwidth (ADR-0034, v1.23) and wait for that milestone.

## Changes and rationale

- **The snapshot value**, a new `rust/src/consensus/snapshot.rs`, ported from
  `Snapshot`:
  - the index, term, key-value state, each client's executed numbers, and how
    many commands it executed, with Java's checks and messages;
  - the membership (ADR-0021) and time (ADR-0024) fields are kept but never
    set yet, so a snapshot prints exactly as Java's: sessions as ranges
    (`{n6:1-7}`), the membership and time only when set;
  - floors (ADR-0022) and registered sessions (ADR-0023) are not ported, so
    their records and printed parts do not arise yet.
- **Values**, in `rust/src/consensus/values.rs`:
  - the notes `SnapshotTaken`, `SnapshotInstalled`, and `SnapshotRestored`,
    with Java's check (index and term at least 1);
  - the message `InstallSnapshot`, whole only, with Java's check that a leader
    holds no snapshot of a later term. Its payload is the snapshot's records.
  - `RaftConfig::is_ported` now accepts a snapshot threshold, so `snapshot=N`
    runs in every ported demo. `chunk=` and `anchor=` are still refused.
- **Servers**, in `rust/src/consensus/node.rs`, as `RaftNode` does it:
  - after applying, a server whose applied entries since its snapshot reach
    the threshold takes a snapshot at its applied index and drops the entries
    it covers;
  - the term at the snapshot's index is the snapshot's term, so the
    consistency check, votes, and AppendEntries anchor across it;
  - a leader whose peer needs an entry the snapshot replaced sends the
    snapshot instead of entries;
  - a follower accepts a snapshot like an AppendEntries of its term. It
    installs it only if it covers more than it committed, keeping the entries
    after it when it holds the snapshot's last entry and discarding the whole
    log otherwise (Figure 5.3). It answers with the snapshot's index as its
    match;
  - a recovery loads the snapshot's state and notes `SnapshotRestored` after
    starting;
  - the executed count includes the commands the snapshot covers.
- **The invariants** check that a snapshot is taken only at the last applied
  index, and that every snapshot taken, installed, or restored has the term of
  the entry applied there. Installing or restoring at `k` makes the next
  applied index `k + 1`, and sets the executed requests to those applied
  anywhere up to `k`.
- **The timeline** moves a server's applied index on an install or restore;
  taking a snapshot moves nothing.
- **The node lines** print `snapshot=...` when a server has one.
- **The `catch-up` demo**, a new `rust/src/app/catch_up.rs`, ported from
  `CatchUpScenario`. Its summary counts snapshots taken, installs, entries
  sent, and the longest log as Java's `RunMetrics` does. `wide=on` and a
  bandwidth change the summary (ADR-0034) and are refused as not yet ported;
  `wide=off` runs.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **The two fixtures:** identical on the first run.
- **`cargo test --release` in `rust/`:**
  - 225 unit tests; the 17 new ones are:
    - 8 from `RaftNodeTest`'s snapshot cases, with Java's tick-by-tick
      expectations unchanged;
    - 2 from `RaftValuesTest`: the snapshot values and the monitor's snapshot
      checks;
    - 5 from `CatchUpScenarioTest`, including Java's hand-checked metrics (17
      snapshots taken, 45 sent, 1 installed, 282 entries sent, logs of 5);
    - 1 from `TimelineTest` and 1 from `ClientScenarioTest`.
  - 28 parity tests. The 4 new ones are the two fixtures, the demo's option
    errors and refusals, and `wide=off`.
- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported.
- **`cargo fmt --check`:** clean.
- **Differential runs against the Java jar:**
  - 875 command lines: `catch-up` with thresholds 0, 1, 2, 3, 4, 8, 16, and 50,
    with no options, `prevote=on`, `checkquorum=on`, and both, each under 5
    seeds and four fault mixes up to `jitter=10 loss=500`, plus drift and two
    region layouts; invalid options; and `snapshot=1`, `2`, `3`, and `8` on
    every other ported demo.
  - 871 matched in stdout, stderr, and exit status.
  - The other 4 are the intended refusals of ADR-0034's options (`wide=on`,
    `chunk=4`, `anchor=on`, `bandwidth=2`), which Java runs.
  - The earlier sweeps ran again on the final binary:
    - R3: 137 lines, 0 mismatches;
    - R4: 295 lines, 0 mismatches;
    - R5: 350 lines, 0 mismatches. Its 5 `snapshot=8` lines, refused before,
      now match Java;
    - R6: 336 lines, 3 mismatches, its `expiry=60` refusals. Its 3
      `snapshot=8` lines now match;
    - R7: 259 lines, its 2 `batchreads=on` refusals;
    - R8: 462 lines, the same 89 as before: 81 `leasevote=on`, 3
      `batchreads=on`, the 3 automatic variants, and the 2 runs that fail in
      both programs with only Java's exception class differing.
- **`java tools/Chronos.java verify`:** not re-run for this commit. Nothing
  under `src/` or `tools/` changed since it last passed.

## Findings and limitations

- GitHub CI still cannot confirm this. Both jobs are refused before starting
  by the account's billing block (see the
  [R3 journal](2026-12-14-r3-rust-raft.md)).
- The finite differential runs are evidence, not proof of equivalence.
- Java also answers held follower reads after an install (ADR-0022) and
  reloads the membership from the snapshot (ADR-0021). Neither feature is
  ported, so neither has an effect here yet.

## Student explain-back

Not assessed. The Rust port is not part of the defense material (ADR-0041).

## Next session

R10: membership changes (v1.10,
[ADR-0021](../05-decisions/0021-membership-changes.md)), with the
`membership` demo's fixtures.
