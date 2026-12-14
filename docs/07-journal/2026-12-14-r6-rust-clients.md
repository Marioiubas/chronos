---
title: "2026-12-14 — R6: clients on the network in Rust"
type: journal
status: verified
created: 2026-12-14
updated: 2026-12-14
tags: [chronos]
---

# 2026-12-14 — R6: clients on the network in Rust

## Intent

The owner asked to continue with R6
([ADR-0041](../05-decisions/0041-rust-port.md)): clients on the network that
retry and are deduplicated (v1.5,
[ADR-0016](../05-decisions/0016-client-retries-and-deduplication.md)). The
parity targets are the `client` demo's three fixtures:
`client-exactly-once.trace`, `client-at-least-once.trace`, and
`client-at-most-once.trace`.

## Changes and rationale

- **Values**, in `rust/src/consensus/values.rs`:
  - `RequestId`, a client and its number, printed `n6#1`;
  - log entries carry the request they came from, which they print and
    compare;
  - two messages, `ClientRequest` and `ClientReply`, with Java's checks and
    printed forms;
  - the applied note gains the request and whether it was a duplicate;
  - two client notes, `CommandCompleted` and `CommandAbandoned`.
- **Servers**, in `rust/src/consensus/node.rs`:
  - a leader appends a client request with its identity and replicates it;
    any other server answers with the leader it knows;
  - a server that is itself a client's server fails the run, as in Java;
  - applying an entry from a request asks the client's implicit session first:
    a number it already ran is ignored, and the entry is noted as a duplicate;
  - the leader that appended an entry of its own term answers the client once
    it applies it, the ignored repeat included;
  - recovering empties the sessions, so the log replays to the same
    decisions.
- **The client**, a new `rust/src/consensus/client.rs`, ported from
  `RaftClient`:
  - writes in order from its start tick, one at a time;
  - first to the first server, then to the hint or the next server;
  - at most once gives up, at least once retries with a new number, and
    exactly once retries with the same number;
  - late answers about other numbers are ignored;
  - it refuses to recover from a crash.
  The Java client's later features are left out rather than imitated:
  reads, windows and floors, sessions, FIFO order, and seen indexes. A read
  operation is refused with a state error until reads are ported.
- **The cluster** takes clients on their own nodes (`with_clients`). Only the
  servers' clocks drift. A client must know exactly the servers, as in Java.
- **The invariants** gain Java's per-incarnation checks: a request runs at
  most once, and is ignored only after it ran. The final-state comparison now
  includes each client's executed numbers.
- **The `client` demo**, `rust/src/app/client.rs`, ported from
  `ClientScenario`, with its mode, Java's messages for a missing or unknown
  mode, and the Raft options.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **The three fixtures:** identical on the first run.
- **`cargo test --release` in `rust/`:**
  - 161 unit tests; the 23 new ones are:
    - 4 from `RaftNodeTest`'s client cases;
    - 9 from `RaftClientTest`. Two are adapted with their reads left out:
      queued inputs and outcomes;
    - 7 from `ClientScenarioTest`;
    - 3 of the port's own: the new values' checks and printed forms, the
      monitor's two request checks, and a sweep of all three modes over 15
      seeds under three fault mixes. Every run keeps the invariants and
      repeats exactly.
  - Some Java cases wait for later milestones:
    - `RaftClientTest`'s cases for reads, windows, floors, FIFO order, and
      home servers;
    - `ClientScenarioTest`'s snapshot case and its metrics case;
    - its even-cluster case, which starts servers from given logs.
  - 18 parity tests. The 4 new ones are the three fixtures, each printed
    twice, and the client demo's option errors.
- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported.
- **`cargo fmt --check`:** clean.
- **Differential runs against the Java jar:**
  - 336 command lines of `client`, in each mode:
    - with no options, `prevote=on`, `checkquorum=on`, and both;
    - each under 6 seeds and four fault mixes, up to `jitter=10 loss=500`;
    - plus drift with bandwidth, regions, and a lossy drifting run;
    - plus invalid and unported lines.
  - 330 matched in stdout, stderr, and exit status.
  - The other 6 are the intended difference: `snapshot=8` and `expiry=60` run
    in Java. Here they are refused with status 2, since snapshots and session
    expiry are not ported yet.
  - The earlier sweeps ran again on the final binary:
    - R3: 137 lines, 0 mismatches;
    - R4: 295 lines, 0 mismatches;
    - R5: 350 lines, with only its 5 intended `snapshot=8` refusals.
- **`java tools/Chronos.java verify`:** not re-run for this commit. Nothing
  under `src/` or `tools/` changed since it last passed.

## Findings and limitations

- GitHub CI still cannot confirm this. Both jobs are refused before starting
  by the account's billing block (see the
  [R3 journal](2026-12-14-r3-rust-raft.md)).
- The finite differential runs are evidence, not proof of equivalence.
- `RequestId` holds only a client and a number. Java's floors, sessions,
  predecessors, and seen indexes are always 0 or empty on this path, so the
  printed forms and the order are the same. They come back as fields when
  their milestones are ported.

## Student explain-back

Not assessed. The Rust port is not part of the defense material (ADR-0041).

## Next session

R7: read-only queries (v1.7,
[ADR-0018](../05-decisions/0018-read-only-queries.md)), with the `stale-read`
demo's two fixtures, `local` and `read-index`.
