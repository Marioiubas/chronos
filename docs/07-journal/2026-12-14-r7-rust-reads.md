---
title: "2026-12-14 — R7: reads at the leader in Rust"
type: journal
status: verified
created: 2026-12-14
updated: 2026-12-14
tags: [chronos]
---

# 2026-12-14 — R7: reads at the leader in Rust

## Intent

The owner asked to continue with R7
([ADR-0041](../05-decisions/0041-rust-port.md)): read-only queries (v1.7,
[ADR-0018](../05-decisions/0018-read-only-queries.md)). The parity targets
are the `stale-read` demo's two fixtures: `stale-read-local.trace` and
`stale-read-read-index.trace`.

## Changes and rationale

- **Values**, in `rust/src/consensus/values.rs`:
  - `ReadMode`, with all five of Java's modes so labels parse and print as in
    Java (`read-index` on the command line, `READ_INDEX` in records);
  - two messages, `ClientQuery` and `QueryReply`, with Java's checks and
    printed forms; an unset key prints `null`, as Java prints it;
  - the client's note `QueryAnswered`;
  - `require_key` and `value_of`, Java's key check and `KeyValue.valueOf`.
- **Servers**, in `rust/src/consensus/node.rs`, following Ongaro 2014, §6.4,
  as `RaftNode` does:
  - a non-leader refuses a query with the leader it knows;
  - a leader answers a `LOCAL` query at once from its own state;
  - a leader holds a `READ_INDEX` query until it has committed an entry of
    its own term (step 1). It then fixes the read index at its commit index
    (step 2) and starts a probe round, sent to every peer at once (step 3).
    Once a majority has echoed that round, it answers from its state (steps
    4 and 5);
  - an AppendEntries carries the round only while a read waits for one, so
    every other message prints as before;
  - a reply in the leader's term confirms every waiting read of its round or
    earlier, a refusal included, since it still accepts the leader;
  - a leader that steps down refuses every waiting read with no hint. A crash
    forgets them and numbers rounds from 1 again.
  Follower, lease, batched, and serializable reads are left out rather than
  imitated. A server sent one of those modes fails the run with a state
  error that names the missing milestone.
- **The client**, in `rust/src/consensus/client.rs`:
  - an operation `?key` is a read, sent as a query in the policy's read mode
    (`READ_INDEX` by default, as Java's `ClientPolicy.of`);
  - a read is always retried with a new number, in every mode, and keeps the
    tick of its first query;
  - an answer of the wrong kind (a query's answer to a write, or the reverse)
    fails the run with Java's message;
  - `with_reads` accepts `LOCAL` and `READ_INDEX`. Reads at a home server get
    Java's error, and `LEASE` a state error until lease reads are ported.
  The R6 refusal of reads is gone.
- **The read judge**, a new `rust/src/consensus/reads.rs`, ported from
  `Reads` without ADR-0036's parts (what a client had seen). A read is stale
  when it was served below a write whose client saw it complete before the
  read began; its value is checked against the executed log at its index.
- **The invariants** run each trace event through the judge first, as Java
  does. They report a value that differs from the log, and a stale read in a
  linearizable mode. A stale `LOCAL` read is measured, not a violation.
- **The `stale-read` demo**, `rust/src/app/stale_read.rs`, ported from
  `StaleReadScenario`, with Java's messages for a missing, unknown, or
  non-leader mode, and the Raft options.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **The two fixtures:** identical on the first run.
- **`cargo test --release` in `rust/`:**
  - 180 unit tests; the 19 new ones are:
    - 7 from `RaftNodeTest`'s read cases, with Java's tick-by-tick
      expectations unchanged;
    - 2 from `RaftValuesTest`: the read values, and the judge with the
      monitor's read checks;
    - 3 from `RaftClientTest`'s read cases. The two R6 cases adapted with their
      reads left out, queued inputs and outcomes, are back in Java's form;
    - 7 from `StaleReadScenarioTest`.
  - Some Java cases wait for later milestones:
    - `RaftClientTest`'s follower-read case and the window, floor, and FIFO
      cases;
    - `StaleReadScenarioTest`'s metrics case, which needs the experiment
      runner;
    - the judge's ADR-0036 cases.
  - 21 parity tests. The 3 new ones are the two fixtures, each printed twice,
    and the demo's option errors.
- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported.
- **`cargo fmt --check`:** clean.
- **Differential runs against the Java jar:**
  - 259 command lines, mostly `stale-read`, in each mode:
    - with no options, `prevote=on`, `checkquorum=on`, and both;
    - each under 6 seeds and four fault mixes, up to `jitter=10 loss=500`;
    - plus drift with bandwidth, two region layouts, and a lossy drifting run;
    - plus invalid and unported lines;
    - plus seeded runs of `client`, `partition`, `stale-leader`,
      `replicate`, and `raft`, whose servers changed.
  - 257 matched in stdout, stderr, and exit status.
  - The other 2 are the intended difference: `batchreads=on` runs in Java.
    Here it is refused with status 2, since batched reads are not ported yet.
  - The earlier sweeps ran again on the final binary, each with only its
    intended refusals of options not yet ported:
    - R3: 137 lines, 0 mismatches;
    - R4: 295 lines, 0 mismatches;
    - R5: 350 lines, its 5 `snapshot=8` refusals;
    - R6: 336 lines, its 6 `snapshot=8` and `expiry=60` refusals.
- **`java tools/Chronos.java verify`:** not re-run for this commit. Nothing
  under `src/` or `tools/` changed since it last passed.

## Findings and limitations

- GitHub CI still cannot confirm this. Both jobs are refused before starting
  by the account's billing block (see the
  [R3 journal](2026-12-14-r3-rust-raft.md)).
- The finite differential runs are evidence, not proof of equivalence.
- Java sends a probe also when a lease bound is set. Lease reads are not
  ported, and a configuration with a lease bound is refused, so here the
  round goes out only while a read waits for one.
- `QueryReply` has no lease flag and `ClientQuery` no seen index yet. Both are
  always false or empty on this path, and Java omits them from the printed
  form then, so the output is the same.

## Student explain-back

Not assessed. The Rust port is not part of the defense material (ADR-0041).

## Next session

R8: leadership transfer (v1.8,
[ADR-0019](../05-decisions/0019-leadership-transfer.md)), with the `handover`
demo's fixtures.
