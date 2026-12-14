---
title: "2026-12-14 — R8: leadership transfer in Rust"
type: journal
status: verified
created: 2026-12-14
updated: 2026-12-14
tags: [chronos]
---

# 2026-12-14 — R8: leadership transfer in Rust

## Intent

The owner asked to continue with R8
([ADR-0041](../05-decisions/0041-rust-port.md)): leadership transfer (v1.8,
[ADR-0019](../05-decisions/0019-leadership-transfer.md)). The parity targets
are the `handover` demo's two fixtures: `handover-transfer.trace` and
`handover-lost-target.trace`. The `crash` variant has no fixture, so it is
compared with the Java jar instead.

## Changes and rationale

- **Values**, in `rust/src/consensus/values.rs`:
  - an input, `TransferLeadership`, and a message, `TimeoutNow`, with Java's
    checks and printed forms;
  - three notes: `TransferStarted`, `TransferAborted`, and `TransferRejected`
    with its four reasons, printed as Java prints them (`reason=BUSY`).
- **Servers**, in `rust/src/consensus/node.rs`, following Ongaro 2014, §3.10,
  as `RaftNode` does:
  - a leader handed a transfer refuses it, in Java's order, when it does not
    lead, is transferring already, is the target itself, or the target is not
    a member. A target that is not a server is invalid input;
  - otherwise it notes the start, starts the transfer timer (the minimum
    election timeout), and stops taking client operations. Commands,
    requests, and queries are refused with the target as hint (Java's
    `acceptsClients` and `hint`);
  - it brings a lagging target up to date, and once a reply shows the target
    stores its whole log, it sends one `TimeoutNow`;
  - the target starts a real election at once, flagged as a transfer's, even
    under PreVote. A stale request, or one a server that may not stand
    receives, is ignored. A leader or candidate of the term fails the run;
  - the timer firing aborts the transfer and the leader takes clients again.
    Stepping down or crashing forgets the transfer and cancels the timer.
  Membership changes, which also make a leader busy in Java, are not ported
  yet; until they are, the busy check is the transfer in progress alone.
- **The invariants** check transfer discipline: a transfer starts only while
  leading its term, to another member, and the leader appends nothing while
  it transfers. An abort, or any state that stops leading the term, ends it.
- **The transfer monitor**, a new `rust/src/consensus/transfers.rs`, ported
  from `Transfers`: each transfer is completed, aborted, or failed by what
  happened first.
- **The timeline**, a new `rust/src/experiment/timeline.rs`, ported from
  `Timeline`: the trace replayed tick by tick into its six series and six
  metrics. The handover summary needs only the unavailable ticks; the rest
  is ported now because it is the same replay. Snapshot, membership, and disk
  notes are not made yet, so their cases cannot arise. Two available leaders
  fail the replay; Java tolerates them only after lost writes (ADR-0038).
- **The `handover` demo**, `rust/src/app/handover.rs`, ported from
  `HandoverScenario`: `transfer`, `crash`, and `lost-target`. The `auto`,
  `down-target`, and `down-auto` variants choose their target automatically
  (ADR-0033, v1.22). They parse as in Java but are refused with status 2 as
  not yet ported.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **The two fixtures:** identical on the first run.
- **`cargo test --release` in `rust/`:**
  - 208 unit tests; the 28 new ones are:
    - 5 from `RaftNodeTest`'s transfer cases, with Java's tick-by-tick
      expectations unchanged;
    - 4 from `RaftValuesTest`: the transfer values, the monitor's transfer
      discipline and targets, and the transfer monitor;
    - 7 from `HandoverScenarioTest`: its named-target cases, and a check that
      the automatic variants are refused;
    - 12 from `TimelineTest`: the cases whose notes the port makes.
  - Some Java cases wait for later milestones:
    - `HandoverScenarioTest`'s automatic-target cases (ADR-0033) and its
      transfer metrics, which need the experiment runner;
    - `TimelineTest`'s snapshot, membership, configuration, and registration
      cases, and the one that runs a whole cluster through `ScenarioRun`.
  - 24 parity tests. The 3 new ones are the two fixtures, each printed twice,
    and the demo's option errors.
- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported.
- **`cargo fmt --check`:** clean.
- **Differential runs against the Java jar:**
  - 462 command lines, mostly `handover`, for each of the three ported
    variants:
    - with no options, `prevote=on`, `checkquorum=on`, both, and
      `leasevote=on`;
    - each under 6 seeds and four fault mixes, up to `jitter=10 loss=500`;
    - plus drift with bandwidth, two region layouts, and a lossy drifting run;
    - plus invalid and unported lines;
    - plus seeded runs of `stale-read`, `client`, `partition`,
      `stale-leader`, `replicate`, and `raft`.
  - 373 matched in stdout, stderr, and exit status.
  - 87 differ as intended. These lines are refused with status 2 here,
    since their features are not ported yet; Java runs them:
    - 81 `leasevote=on` lines;
    - 3 `batchreads=on` lines;
    - the 3 automatic variants.
  - The other 2 are `handover crash seed=0 jitter=10 loss=500`, with and
    without `checkquorum=on`:
    - no leader is ever available, so both programs fail with exit status 1,
      no output, and the message `No value present`;
    - only Java's exception class differs (`NoSuchElementException` from
      `orElseThrow`, not `IllegalStateException`), which the comparison
      script does not accept.
  - The earlier sweeps ran again on the final binary, each with only its
    intended refusals of options not yet ported:
    - R3: 137 lines, 0 mismatches;
    - R4: 295 lines, 0 mismatches;
    - R5: 350 lines, its 5 `snapshot=8` refusals;
    - R6: 336 lines, its 6 `snapshot=8` and `expiry=60` refusals;
    - R7: 259 lines, its 2 `batchreads=on` refusals.
- **`java tools/Chronos.java verify`:** not re-run for this commit. Nothing
  under `src/` or `tools/` changed since it last passed.

## Findings and limitations

- GitHub CI still cannot confirm this. Both jobs are refused before starting
  by the account's billing block (see the
  [R3 journal](2026-12-14-r3-rust-raft.md)).
- The finite differential runs are evidence, not proof of equivalence.
- Java gives up the vote lease when a transfer starts (ADR-0024) and refuses
  held FIFO writes (ADR-0028). Neither feature is ported, and a configuration
  that needs them is refused, so neither has an effect here yet.

## Student explain-back

Not assessed. The Rust port is not part of the defense material (ADR-0041).

## Next session

R9: snapshots and log compaction (v1.9,
[ADR-0020](../05-decisions/0020-snapshots-and-log-compaction.md)), with the
`catch-up` demo's fixtures.
