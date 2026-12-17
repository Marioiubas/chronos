---
title: "2026-12-17 — R19: message sizes and chunked snapshots in Rust"
type: journal
status: verified
created: 2026-12-17
updated: 2026-12-17
tags: [chronos]
---

# 2026-12-17 — R19: message sizes and chunked snapshots in Rust

## Intent

R19 continues the R series the owner authorized without asking before each
milestone ([ADR-0041](../05-decisions/0041-rust-port.md)). It ports message
sizes and chunked snapshots (v1.23,
[ADR-0034](../05-decisions/0034-message-sizes-and-chunked-snapshots.md)):

- `catch-up wide=on`: a key per write (`k01=1`, `k02=2`, ...), so the state
  grows with the log;
- `chunk=C`: a snapshot sent in chunks of C records, one at a time;
- `anchor=on`: no snapshot for a follower only one reply behind;
- the catch-up summary's `records-sent`, `snapshot-records`, and
  `catch-up-ticks` whenever one of these options or a bandwidth is used.

The network's bandwidth (`bandwidth=B`, records a link carries per tick) and
the message sizes it reads were already in the Rust engine; until now the
demos refused `chunk=` and `anchor=`, and `catch-up` also refused `wide=` and
`bandwidth=`.

The parity targets are Java's golden traces
`catch-up-wide-snapshot8-chunk4-bandwidth2.trace` and
`catch-up-snapshot4-anchor.trace`.

## Changes and rationale

- **Snapshots**, in `rust/src/consensus/snapshot.rs`: `slice(from, to)` takes
  records in the order Java uses (keys, then clients' sessions and floors,
  then registered sessions) under the whole snapshot's header; `append` puts
  the next slice back, checking the header and the position with Java's
  messages.
- **Messages**, in `rust/src/consensus/values.rs`:
  - `InstallSnapshot` gains `offset` and `done`. A whole snapshot (offset 0,
    done) prints as before; a chunk adds `, offset=X, done=Y`. A negative
    offset is refused with Java's message.
  - `SnapshotReply[term, index, received]` is new: a follower's answer to a
    chunk that did not complete the snapshot.
  - A chunk's payload is its records, as the bandwidth needs.
- **Servers**, in `rust/src/consensus/node.rs`, as Java's `RaftNode`:
  - a follower keeps a partial snapshot. It appends a chunk of the same
    snapshot (same index and term) only right after the records it holds, and
    a first chunk of another snapshot replaces them; any other chunk changes
    nothing. The last chunk installs the snapshot. A crash loses the partial
    snapshot;
  - a leader keeps, per peer, the snapshot it sends in chunks and how many
    records the peer holds. It keeps that snapshot once the peer holds part of
    it, and renews it (from record 0) when the peer holds nothing yet and the
    leader has a newer one, or when the peer no longer needs it;
  - a `SnapshotReply` of the leader's term counts as hearing from the peer,
    for CheckQuorum and for an automatic transfer's choice (ADR-0033). One that
    moves the offset sends the next chunk at once;
  - a learner's records count as progress for a membership change's catch-up
    timer, measured on the slowest learner since its match index last grew
    (ADR-0032). A new leadership forgets every transfer and mark;
  - with `anchor=on`, a peer whose next entry the snapshot replaced gets
    entries anchored at the snapshot instead, if the leader already sent it
    the snapshot's last entry in this term, had no refusal since, and heard
    from it within the minimum election timeout.
- **The demo**, in `rust/src/app/catch_up.rs`: `wide`, the `-wide` name, and
  the three summary fields. `records_sent` and `catch_up_ticks` count from the
  trace as Java's `RunMetrics` does (`RECORDS_SENT`, `SNAPSHOT_RECORDS`,
  `CATCH_UP_TICKS`).
- **Options**: `chunk=` and `anchor=` are no longer refused anywhere, and
  `catch-up` takes `wide=` and `bandwidth=`. The parity tests that used
  `anchor=on` or `chunk=4` as an example of a refused option now use `disk=4`.
- **The monitor**: Java's comparison of the states of servers that applied
  the same index (ADR-0034) was already ported (R9). Nothing changed there.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **The fixtures:** both are identical, on the first run.
- **`cargo test --release` in `rust/`:**
  - 350 unit tests, 20 of them new:
    - 16 in `rust/src/consensus/tests/chunks.rs`, from Java's
      `SnapshotTransferTest` and `SnapshotPartsTest`, with the same schedules
      and expected lines: slicing and appending; chunks one at a time; a lost
      part; a chunk answer as hearing for CheckQuorum; a follower appending in
      order; another snapshot's first chunk and a crash; a chunk of a
      committed snapshot; another term at the same index; a transfer keeping
      its snapshot; a learner's chunks as progress; a joint change waiting on
      its slowest learner; the anchor and a refusal; a chunk answer reopening
      the anchor's window; a new leadership starting from record 0; an answer
      of an earlier term; a new leadership forgetting the marks.
    - 4 in `rust/src/app/catch_up_tests.rs`, from Java's `CatchUpSizesTest`,
      with its hand-checked numbers: the wide commands; 881 records sent
      without snapshots and 507 (225 in snapshots) with T = 8, 5 catch-up ticks
      each; the anchor changing nothing at T = 8 and sparing the second
      install at T = 4, with the anchored messages of t=67, 72, 75, and 307;
      the wide chunks delivered at t=303, 309, 315, 321, 327, and 333, a
      catch-up of 40 ticks against 11 for the whole snapshot, and 530 against
      958 records.
  - 61 parity tests. The two new ones are the fixtures.
  - Not ported as unit tests: Java's property over faults (chunks, anchors,
    and bandwidth with loss and crashes), the learner abort cases, and the
    automatic transfer in the middle of a chunked install. The sweep covers
    the options with faults across the demos.
- **Mutation probes:**
  - the anchor without its "heard from lately" condition: three tests fail;
  - a new leadership keeping the learners' marks: one test fails.
  With the code restored, they pass, and the sweep's binary was built after.
- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported.
- **`cargo fmt --check`:** clean.
- **Differential runs against the Java jar:** see
  [Sweep results](#sweep-results).
- **`java tools/Chronos.java verify`:** not re-run for this commit. Nothing
  under `src/` or `tools/` changed since it last passed.

### Sweep results

`diff19.sh`, on a binary pinned after a clean `cargo build --release`,
against `build/chronos.jar` (Temurin 25.0.5.1): **587 lines compared, 2
mismatches**. Each line compares stdout, stderr, and the exit code. The lines
cover:

- `catch-up` with and without `wide=on`, under `snapshot=8`, `chunk=4`,
  `chunk=4 bandwidth=2`, `snapshot=4 anchor=on`, `chunk=2 anchor=on`,
  `chunk=1 bandwidth=1`, `bandwidth=3` alone, chunks with PreVote and
  CheckQuorum, and `chunk=3 anchor=on leasevote=on`;
- seeds 0, 7, 42, and -5 with no faults, jitter 1 and loss 50, jitter 3 and
  loss 150, and jitter 10 and loss 500; `drift=` with faults; and
  `regions=abbaa far=8`;
- sixteen other demos and variants (`raft`, `replicate`, both `partition`
  placements, `stale-leader`, `client`, `stale-read`, `handover transfer` and
  `down-auto`, `membership add`, `replace-joint`, and `add-ahead`,
  `pipeline 4`, `readers follower`, `sessions stop`, and `drift lease 100`)
  under `snapshot=4 chunk=2`, `snapshot=4 anchor=on`,
  `snapshot=3 chunk=1 anchor=on bandwidth=2`, and `bandwidth=1`, on three
  lossy seeds and without faults;
- the options' refusals (`wide=yes`, `chunk=-1`, `anchor=maybe`,
  `bandwidth=-2`, `chunk=x`).

The two mismatches are intended: `catch-up wide=on snapshot=8 chunk=4 disk=4`
and `readers serializable chunk=2 snapshot=4`. Java runs them, and Rust
refuses `disk=4` and `serializable` (exit 2) until v1.27's and v1.24's
milestones.

## Findings and limitations

- GitHub CI still cannot confirm this. Both jobs are refused before starting
  by the account's billing block (see the
  [R3 journal](2026-12-14-r3-rust-raft.md)).
- The finite differential runs are evidence, not proof of equivalence.
- Plans' `bandwidth=B` and `chunk=C` in cluster lines and `metrics sizes` come
  with the experiment runner.

## Student explain-back

Not assessed. The Rust port is not part of the defense material (ADR-0041).

## Next session

R20: serializable reads (v1.24,
[ADR-0035](../05-decisions/0035-servers-in-regions.md),
`readers serializable`); the regions of v1.24 already run.
