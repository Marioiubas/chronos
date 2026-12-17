---
title: "2026-12-17 — R16: sessions, continued, in Rust"
type: journal
status: verified
created: 2026-12-17
updated: 2026-12-17
tags: [chronos]
---

# 2026-12-17 — R16: sessions, continued, in Rust

## Intent

R16 continues the R series the owner authorized without asking before each
milestone ([ADR-0041](../05-decisions/0041-rust-port.md)). It ports sessions,
continued (v1.19, [ADR-0030](../05-decisions/0030-sessions-continued.md)):

- `retried=on`: clients retry their registrations and keep-alives with the
  same numbers, as an exactly-once write is retried;
- `maxsessions=N`: a server keeps at most N sessions open and evicts the least
  recently used.

The parity target is Java's golden check for this milestone,
`sessions reregister retried=on maxsessions=4 expiry=0`
(`sessions-reregister-retried-maxsessions4.trace`).

## Changes and rationale

- **Values**, in `rust/src/consensus/values.rs`: `SessionExpired` gains
  `evicted`, printed as `, evicted=true` only when set, as Java's record does.
- **Sessions**, in `rust/src/consensus/sessions.rs`:
  - `register` takes the bound and returns the session with the sessions it
    evicted;
  - a copy of a registration whose session is open opens nothing. It answers
    with that session and counts as activity there (ADR-0030, item 2);
  - otherwise, while the bound is reached, the session whose latest entry is
    oldest is evicted, then the new one opens.
- **Servers**, in `rust/src/consensus/node.rs`:
  - time expiry runs before eviction, so a timeout that makes room evicts
    nothing (item 8);
  - evictions are observed as `SessionExpired` with `evicted=true`;
  - each server keeps its peak of open sessions, also after installing or
    restoring a snapshot.
- **Clients**, in `rust/src/consensus/client.rs`, with `SessionPolicy::with_retries`:
  - a retried registration keeps its number on every attempt. A new
    registration after an expiry takes the next number (item 1);
  - a retried keep-alive has its own timer, `keepalive-retry`. It holds the
    floor until a success, even after a refusal;
  - a refusal sends it again at once to the hint. The timer sends it to the
    server after the one it went to (item 5);
  - a late success makes the leader that applied it the guess;
  - an expired session cancels the retry timer.
- **Monitor**, in `rust/src/consensus/invariants.rs`:
  - an eviction must come just before a registration that opens a session;
  - it must remove the least recently used session;
  - a session evicted on one server and expired by time on another, before
    one index, is reported, as in Java.
- **Metrics**, in `rust/src/app/client_metrics.rs`, as `RunMetrics` counts
  them: registrations applied as copies, sessions evicted, the peak of open
  sessions over every member, and sessions lost.
- **The demo:** `sessions stop|reregister [retried=on] [maxsessions=N]`.
  - The scenario's name gains `-retried`, and `-maxsessionsN` as before.
  - The summary adds `retried=on` after the policy and `maxsessions=N` after
    the timeout.
  - With either option, the summary also gives `copies`, `evicted`, `peak`,
    and `lost`.
  - `maxsessions=N` is still refused by every other demo, with Java's message.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **The fixture:** identical.
- **`cargo test --release` in `rust/`:**
  - 306 unit tests. The 15 new ones port Java's `SessionRetentionTest`, and
    the retried cases of `SessionClientTest`, with the same schedules and
    expected lines:
    - n1 leading alone with scripted clients:
      - a copy opens nothing while its session is open;
      - a copy after its session expired opens another;
      - the bound evicts the least recently used session;
      - a timeout that makes room evicts nothing;
      - a copy is activity in its session;
    - the monitor's registration and eviction rules over hand-built traces,
      every case of Java's;
    - a scripted client:
      - a retried registration keeps its number;
      - registering again takes a new number;
      - a keep-alive is sent again until answered;
      - a late success makes its leader the guess;
      - a keep-alive holds the floor until a success, even when refused;
      - a refused keep-alive goes to the hint;
      - the retry timer moves on from where the keep-alive went;
      - an expired keep-alive is not retried.
  - 54 parity tests. The new one is the fixture. The refusal example is now
    `retried=on maxsessions=4 anchor=on`.
  - Java's snapshot and installed-snapshot retention cases are not ported as
    unit tests. The differential sweep covers `snapshot=N` with the bound.
- **A mutation probe:** evicting the most recently used session instead makes
  `the_bound_evicts_the_least_recently_used_session` fail. With the code
  restored, it passes.
- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported.
- **`cargo fmt --check`:** clean.
- **Differential runs against the Java jar:** see
  [Sweep results](#sweep-results).
- **`java tools/Chronos.java verify`:** not re-run for this commit. Nothing
  under `src/` or `tools/` changed since it last passed.

### Sweep results

`diff16.sh`, on a binary pinned after a clean `cargo build --release`,
against `build/chronos.jar` (Temurin 25.0.5.1): **1,484 lines compared, 1
mismatch**. Each line compares stdout, stderr, and the exit code. The lines
cover:

- `sessions stop` and `reregister`, with `retried` off and on, `maxsessions`
  0, 1, 2, 3, 4, and 6, and `expiry` at the default, 0, 20, and 150;
- seeds, jitter and loss, `drift=`, and `regions=`;
- the option sets `prevote=on`, `checkquorum=on`, both, `leasevote=on`,
  `snapshot=4`, `snapshot=6` with PreVote and CheckQuorum, and
  `expiry=40 snapshot=5`;
- refusals.

The one mismatch is intended:
`sessions reregister retried=on maxsessions=4 anchor=on`. Java runs it, and
Rust refuses `anchor=on` (exit 2) until v1.23's milestone.

## Findings and limitations

- The first sweep run showed false mismatches at `maxsessions=2` and `3`.
  The pinned binary had been copied after the mutation probe's
  `cargo test --release` rebuilt `target/release/chronos` with the mutation in
  it, and before the source was rebuilt. The sweep was stopped and run again
  on a fresh build. From now on the binary is pinned only after a clean
  `cargo build --release`.
- R15 and R16 went into one commit, because they change the same files.
  Each journal records its own checks.
- GitHub CI still cannot confirm this. Both jobs are refused before starting
  by the account's billing block (see the
  [R3 journal](2026-12-14-r3-rust-raft.md)).
- The finite differential runs are evidence, not proof of equivalence.
- `metrics retention` and `maxsessions=N` in plans' cluster lines come with
  the experiment runner. Their use in `lab` comes with the laboratory.
- Java counts keep-alives sent again (`KEEPALIVE_RETRIES`) only for plans.
  That count comes with the experiment runner.

## Student explain-back

Not assessed. The Rust port is not part of the defense material (ADR-0041).

## Next session

R17: catching up ahead and joint consensus (v1.21,
[ADR-0032](../05-decisions/0032-joint-consensus-and-catch-up-ahead.md),
`membership add-ahead`, `replace`, `replace-joint`).
