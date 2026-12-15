---
title: "2026-12-15 — R12: session expiry in Rust"
type: journal
status: verified
created: 2026-12-15
updated: 2026-12-15
tags: [chronos]
---

# 2026-12-15 — R12: session expiry in Rust

## Intent

The owner agreed to continue with R12
([ADR-0041](../05-decisions/0041-rust-port.md)): session expiry (v1.12,
[ADR-0023](../05-decisions/0023-session-expiry.md)). Clients register a
session, keep it alive, and lose it when the servers have heard nothing in it
for longer than the session timeout. The parity targets are two fixtures:

- `sessions-stop.trace`;
- `sessions-reregister.trace`.

The third fixture of this demo,
`sessions-reregister-retried-maxsessions4.trace`, needs retried registrations
and a bound on open sessions (ADR-0030, v1.19). It waits for that milestone.

## Changes and rationale

- **Values**, in `rust/src/consensus/values.rs`, each checked and printed as
  Java does:
  - a request carries its session: 0 (the client's implicit one) or the index
    that registered it;
  - a log entry may carry a time, the tick its leader appended it at.
    Registration and keep-alive entries are checked as Java checks them;
  - the messages `RegisterClient` and `RegisterReply`, and a client reply may
    say `expired=true`;
  - the notes `SessionExpired`, `SessionOpened`, and `SessionLost`. An
    applied entry's note says whether its request was in an expired session,
    and its time.
- **Sessions**, a new `rust/src/consensus/sessions.rs`, ported from Java's
  `Sessions`:
  - implicit sessions, keyed by client, never expire;
  - registered sessions, named by their registration's index, record their
    last activity and can expire;
  - a request runs, is a duplicate, or is refused as expired;
  - a copy of a registration opens nothing. This is ADR-0030's check, kept
    because the snapshot format already carries what it needs.
- **Snapshots**, in `rust/src/consensus/snapshot.rs`: a snapshot keeps the
  registered sessions, each printed as `client#registration:<floor,ranges@lastActive last=N`,
  with Java's checks.
- **Servers**, in `rust/src/consensus/node.rs`, as `RaftNode` does it:
  - with a session timeout, a leader stamps each entry with the later of now
    and the last entry's time, so a log's times never decrease;
  - before applying an entry, every server expires the sessions last active
    before the entry's time minus the timeout, and observes
    `SessionExpired`. The decision depends only on the log, so every server
    expires the same sessions at the same index;
  - a registration opens a session named by its index and is answered with
    `RegisterReply`. A request in a session the server has no record of does
    not run, and is answered `expired=true`.
- **The monitor**, in `rust/src/consensus/invariants.rs`: every server must
  expire the same sessions before the same index, open the same session for
  a registration, and refuse a request as expired only when its session is
  not open. These are Java's `RaftInvariants` session checks, with their
  messages.
- **Clients**, in `rust/src/consensus/client.rs`:
  - a session policy: a keep-alive interval and what to do after an expiry
    (`stop` or `reregister`);
  - registration under a `register` timer, a new number per attempt;
  - keep-alives every interval while nothing is outstanding, not retried;
  - after an expiry the client observes `SessionLost`. It then either stops,
    abandoning everything, or registers again and resends what was
    outstanding with new numbers.
- **The demo**, a new `rust/src/app/sessions.rs`, ported from
  `SessionsScenario`: `sessions stop` and `sessions reregister`, with Java's
  default timeout of 60 unless `expiry=` is named.
  - `retried=off` and `maxsessions=0` are accepted.
  - `retried=on` and `maxsessions=N` above 0 are refused as not yet ported
    (ADR-0030).
- **Options:** `expiry=T` now runs in every Raft demo; the earlier sweeps'
  `expiry=60` refusals are gone.
- **Metrics**, in `rust/src/app/client_metrics.rs`: registrations, sessions
  expired, replies for expired sessions, and live sessions, as Java's
  `RunMetrics` computes them. A request in an expired session counts as not
  executed.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **The two fixtures:** identical.
- **`cargo test --release` in `rust/`:**
  - 277 unit tests. The 10 new ones are:
    - 6 for `Sessions`: implicit sessions, registration, unknown and foreign
      sessions, copies of a registration, expiry, and snapshots;
    - 2 for the values' printed forms and checks;
    - 2 for the demo: at least three servers, and with no timeout no session
      expires and every command runs once.
  - 44 parity tests. The 4 new ones are the two fixtures, the defaults
    named explicitly, and the demo's option errors and refusals.
- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported.
- **`cargo fmt --check`:** clean.
- **Differential runs against the Java jar:**
  - 689 command lines:
    - `sessions stop` and `sessions reregister`, each with eleven option
      sets (none, three timeouts, `prevote=on`, `checkquorum=on`, both,
      `leasevote=on`, and three with `snapshot=`);
    - each under 5 seeds and four fault mixes up to `jitter=10 loss=500`,
      plus drift and two region layouts;
    - `expiry=T` with every earlier demo, with and without faults;
    - invalid command lines.
  - 685 matched in stdout, stderr, and exit status.
  - The other 4 are the intended refusals, all of which Java runs:
    `retried=on` (twice), `maxsessions=4`, and `batchreads=on`.
  - The earlier sweeps ran again on the final binary:
    - R3: 137 lines, 0 mismatches;
    - R4: 295 lines, 0 mismatches;
    - R5: 350 lines, 0 mismatches;
    - R6: 336 lines, 0 mismatches. Its 3 `expiry=60` refusals now match
      Java;
    - R7: 259 lines, its 2 `batchreads=on` refusals;
    - R8: 462 lines, 8 mismatches. These are 3 `batchreads=on` refusals,
      the 3 automatic variants, and the 2 runs that fail in both programs,
      where only Java's exception class differs;
    - R9: 875 lines, its 4 ADR-0034 refusals;
    - R10: 1,009 lines, 4 refusals. Its `expiry=60` refusal now matches;
    - R11: 1,262 lines, 3 refusals. Its `expiry=60` refusal now matches.
- **`java tools/Chronos.java verify`:** not re-run for this commit. Nothing
  under `src/` or `tools/` changed since it last passed.

## Findings and limitations

- GitHub CI still cannot confirm this. Both jobs are refused before starting
  by the account's billing block (see the
  [R3 journal](2026-12-14-r3-rust-raft.md)).
- The finite differential runs are evidence, not proof of equivalence.
- Both fixtures matched on the first run. The parts written ahead of the
  demo (values, sessions, the monitor, clients) were each ported line by
  line from their Java classes.
- The session metrics are used only by the demo's summary. The experiment
  columns (`metrics expiry`, `metrics retention`) come with the experiment
  runner.

## Student explain-back

Not assessed. The Rust port is not part of the defense material (ADR-0041).

## Next session

R13: lease reads with clocks that drift (v1.13,
[ADR-0024](../05-decisions/0024-lease-reads.md)), with the `drift` demo's
fixtures.
