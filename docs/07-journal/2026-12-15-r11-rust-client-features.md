---
title: "2026-12-15 — R11: client features in Rust"
type: journal
status: verified
created: 2026-12-15
updated: 2026-12-15
tags: [chronos]
---

# 2026-12-15 — R11: client features in Rust

## Intent

The owner agreed to continue with R11
([ADR-0041](../05-decisions/0041-rust-port.md)): client features (v1.11,
[ADR-0022](../05-decisions/0022-client-features.md)). That means a client
with several operations in flight, and reads answered at a follower. The
parity targets are five fixtures:

- `pipeline-1.trace` and `pipeline-4.trace`;
- `readers-read-index.trace`, `readers-follower.trace`, and
  `readers-follower-regions-abbaa-far8.trace`.

The other five fixtures of these demos wait for later milestones:

- `pipeline-4-fifo` and `pipeline-4-fifo-jitter2` need FIFO order (ADR-0028,
  v1.17);
- `readers-*-batchreads` needs one probe round for many reads (ADR-0027,
  v1.16);
- `readers-serializable` needs serializable reads (ADR-0035, v1.24).

## Changes and rationale

- **Values**, in `rust/src/consensus/values.rs`:
  - a request may carry a floor. The floor is 0 (none) or between 1 and the
    request's sequence number, with Java's check and message. It prints
    `, floor=N` only when set. The exactly-once monitor compares requests
    without their floor;
  - the messages `ReadIndex` (a follower asks the leader) and
    `ReadIndexReply` (the leader grants a read index or refuses), checked and
    printed as Java does.
- **Snapshots**, in `rust/src/consensus/snapshot.rs`: a snapshot keeps each
  client's floor and prints it first, as `client:<floor,ranges`. A session
  keeps no number below its floor, which the snapshot checks.
- **Servers**, in `rust/src/consensus/node.rs`, as `RaftNode` does it:
  - a session counts every number below its client's floor as executed.
    Every applied copy, a duplicate included, raises the floor and forgets
    the smaller numbers;
  - a follower read is queued at the follower. The follower sends one
    `ReadIndex` to the leader under a `readindex` timer of the minimum
    election timeout. The leader treats it like a read-index query and
    replies. The follower answers its reads once it has applied the read
    index, after applying entries or installing a snapshot. A grant stays
    valid whatever happens next. A refusal or the timer firing refuses the
    reads of that request. A server that no longer follows a known leader
    refuses waiting reads instead of asking;
  - a crash forgets the queued reads and the outstanding request. The
    floors come back from the snapshot and grow again as entries are
    applied.
- **Clients**, in `rust/src/consensus/client.rs`:
  - a window of operations in flight, each retried on its own timer
    (`request-SLOT` when the window is above 1);
  - each write carries its client's floor, the lowest write still without a
    success, when the window is above 1;
  - a reader may have a home server. Its reads go there first and then
    follow the leader hints and guesses as any read does.
  - The policy checks run in Java's order, with Java's messages.
- **Metrics**, a new `rust/src/app/client_metrics.rs`: completed
  operations, finish time, duplicates, reordered answers, the largest
  session, and the busiest server, each computed as Java's `RunMetrics`
  does.
- **The demos**, ported from `PipelineScenario` and `ReadersScenario`:
  - `pipeline W` (a new `rust/src/app/pipeline.rs`). `fifo=off` is
    accepted; `fifo=on` is refused as not yet ported;
  - `readers read-index` and `readers follower` (a new
    `rust/src/app/readers.rs`). `serializable` is refused as not yet ported.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **The five fixtures:** identical.
- **`cargo test --release` in `rust/`:**
  - 267 unit tests; the 13 new ones are:
    - the 4 tests of `ClientFeaturesTest`, with Java's tick-by-tick
      expectations unchanged;
    - 5 for floors and follower reads: sessions below their floor, floors in
      snapshots, the request's floor check and printed form, every invariant
      with pipelined clients, and follower reads that are never stale under
      faults;
    - 4 client tests: a window retried slot by slot, the floor, home reads,
      and the policy checks.
  - 40 parity tests. The 7 new ones are the five fixtures, the demos'
    option errors and refusals, and `fifo=off` as the default.
- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported.
- **`cargo fmt --check`:** clean.
- **Differential runs against the Java jar:** running when this was first
  committed; the results follow in the next commit.
- **`java tools/Chronos.java verify`:** not re-run for this commit. Nothing
  under `src/` or `tools/` changed since it last passed.

## Findings and limitations

- GitHub CI still cannot confirm this. Both jobs are refused before starting
  by the account's billing block (see the
  [R3 journal](2026-12-14-r3-rust-raft.md)).
- The finite differential runs are evidence, not proof of equivalence.
- The client metrics are used only by the two demos' summaries. The
  experiment columns (`metrics clients`, `metrics sessions`,
  `metrics load`) come with the experiment runner.

## Student explain-back

Not assessed. The Rust port is not part of the defense material (ADR-0041).

## Next session

R12: session expiry (v1.12,
[ADR-0023](../05-decisions/0023-session-expiry.md)), with the `sessions`
demo's fixtures.
