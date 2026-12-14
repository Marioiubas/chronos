---
title: "2026-12-14 — R4: replication and partitions in Rust"
type: journal
status: verified
created: 2026-12-14
updated: 2026-12-14
tags: [chronos]
---

# 2026-12-14 — R4: replication and partitions in Rust

## Intent

The owner asked to finish the Rust port before any new work
([ADR-0041](../05-decisions/0041-rust-port.md)). This entry covers R4:
replication, recovery, partitions, and client commands. The target is parity
with `replicate.trace`, `partition-minority-leader.trace`, and
`partition-majority-leader.trace`.

## Changes and rationale

- **Client commands as input.** `RaftBody` gains `ClientCommand`, which is
  scenario input as in Java (ADR-0009), and `RaftNote` gains
  `CommandRejected`.
  - A leader appends the command and replicates it at once.
  - Any other server refuses it visibly, naming the leader it knows (or
    `null`).
  - A `ClientCommand` arriving as a server message is refused as invalid
    input. In Java's type system it is not a message at all.
- **`RaftCluster`** gains:
  - `committed_membership`: still the bootstrap membership, until membership
    changes are ported;
  - `converged`: every member has the same last entry, has applied through
    it, and holds the same entries;
  - `current_leader_among`: the leader on one side of a partition. As in
    Java, it fails on an unknown node rather than skipping it.
- **The scenarios**, each a reading of its Java class:
  - `rust/src/app/replicate.rs`;
  - `rust/src/app/partition.rs`, including `run_to_first_leader`, the shared
    wait for a leader that both partition-style demos use;
  - `rust/src/app/stale_leader.rs`. Its Java fixture runs with PreVote and
    CheckQuorum, which are not ported yet, but the demo with every option off
    is core behaviour. So it is ported now and checked against the Java jar.
- **Options.** The four demos parse options as Java's `raftOptions` does. A
  valid option that turns a feature on is refused with the port's message,
  naming the demo, for example `partition majority-leader prevote=on`, with
  status 2.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **`cargo test --release` in `rust/`:**
  - 116 unit tests. The 5 new ones:
    - 2 port `RaftNodeTest` cases with their expected lines: batching twenty
      commands, and refusing commands visibly;
    - 1 checks that a client command sent as a server message is refused;
    - 1 checks convergence and the leader among one side;
    - 1 is a sweep: the four demos, for 25 seeds under three fault mixes.
      Every run that finds a leader ends `invariants=ok` and repeats exactly.
  - 12 parity tests:
    - `replicate` and both partition placements print their fixtures byte
      for byte, twice;
    - invalid options give Java's messages and status 2;
    - unported options give the port's message and status 2;
    - a run with no leader fails with status 1.
- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported.
- **`cargo fmt --check`:** clean.
- **Differential runs against the Java jar** (built from the unchanged Java
  sources):
  - 295 command lines across the four demos. Each demo ran with:
    - 45 network variants: seeds 0, 1, 7, 42, and -5; jitter 0, 3, and 10;
      loss 0, 150, and 500;
    - 18 with drift and bandwidth;
    - 3 with regions;
    - 7 invalid lines.

    The partition demo also ran with no placement, an invalid placement, and
    an invalid seed.
  - The 137 `raft` lines from R3 ran again.
  - Both sets matched: 0 mismatches. The final sweep log is at
    `scratchpad/final-sweep.log` for this session only.
- **`java tools/Chronos.java verify`:** not re-run for this commit. Nothing
  under `src/` or `tools/` changed since it last passed (788 tests).

## Findings and limitations

- **How a failed run is compared.** Six of the 295 lines are runs with heavy
  loss and no leader between ticks 80 and 300.
  - Both programs print nothing on stdout and exit 1, with the same message:
    "No leader from t=80 to t=300 to place the partition around".
  - Java reports it as an uncaught `IllegalStateException` with a stack
    trace. The port prints the message line alone.
  - The sweep therefore treats a failed run as matching when stdout and the
    exit status match and Java's first stderr line is the uncaught exception
    carrying the port's message. Stack traces are Java-specific and not part
    of the behaviour the port must reproduce.
- **GitHub CI still cannot confirm this.** Both jobs, including the new
  `rust-port` job, are refused before starting by the account's billing block
  (see the [R3 journal](2026-12-14-r3-rust-raft.md)).
- The finite differential runs are evidence, not proof of equivalence.

## Student explain-back

Not assessed. The Rust port is not part of the defense material (ADR-0041).

## Next session

R5: the v1.1 to v1.28 options, in the order they were built, starting with
PreVote (ADR-0012), whose fixture is
`partition-majority-leader-prevote.trace`. Clients on the network (ADR-0016,
the `client` demo) come at their own place in that order.
