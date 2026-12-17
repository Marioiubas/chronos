---
title: "2026-12-17 — R21: reads that follow what a client has seen, in Rust"
type: journal
status: verified
created: 2026-12-17
updated: 2026-12-17
tags: [chronos]
---

# 2026-12-17 — R21: reads that follow what a client has seen, in Rust

## Intent

R21 continues the R series the owner authorized without asking before each
milestone ([ADR-0041](../05-decisions/0041-rust-port.md)). It ports v1.25,
reads that follow what a client has seen
([ADR-0036](../05-decisions/0036-reads-that-follow-what-a-client-has-seen.md)),
and its demo, `read-back` with `seen=on`. Four clients each write their own key
and read it back at the server they sit with. With `seen=on` each client keeps
the highest log index any answer has given it and sends it with every request.
A server then answers the client's reads only from a state at least that far.

The parity target is Java's golden trace
`read-back-serializable-seen-regions-abbaa-far8.trace`.

## Changes and rationale

- **Values**, in `rust/src/consensus/values.rs`:
  - `ClientQuery`, `ClientRequest`, and `RequestId` gain `seen`, absent for a
    client that does not track. It prints last, as `, seen=N`, only when
    present, so every message of a run without the option prints as before.
  - `RequestId::identity` drops `seen`, as Java's does. Its derived order puts
    an absent `seen` first, as Java's `compareTo` does.
  - `ClientReply` gains `index`, printed after the hint when above 0. Only a
    success may name one.
  - There is a new note, `QueryHeld`, with the Java record's checks.
  - The validation messages are Java's.
- **Servers**, in `rust/src/consensus/node.rs`:
  - A `SERIALIZABLE` query whose `seen` is above what the server has applied
    waits among the follower reads to apply. Its read index is `seen`, and the
    answer carries the server's own hint, not its leader. A crash loses the
    held query, as it loses other volatile reads.
  - A leader that has applied less than `seen` serves a `LOCAL` query, or a
    `LEASE` query under its lease, by ReadIndex instead of answering at once.
  - Each of these holds observes `QueryHeld`.
  - The leader that applies a request carrying `seen` answers its success with
    the entry's index. A duplicate copy is answered with that copy's index.
- **Clients**, in `rust/src/consensus/client.rs`:
  - `ClientPolicy::with_seen` turns tracking on, and every other policy
    builder keeps the setting.
  - A tracking client raises `seen` with every `ClientReply` or `QueryReply`
    index it receives, late ones included, before it acts on the answer.
  - It sends `seen` with queries, writes, and keep-alives, on both
    keep-alive paths (ADR-0030). Registrations carry nothing.
- **Reads and the monitor**, in `rust/src/consensus/reads.rs` and
  `invariants.rs`:
  - `Reads` now also follows sent queries and delivered answers. For each
    query it records what the client had seen at the time, as `Before`: the
    highest first execution among the client's acknowledged writes, the
    highest index among its answered reads, and whether the query was
    tracked.
  - The answer that completes a read is linked to the attempt it answered, so
    a read is judged against that attempt's `Before`.
  - `missed_own_write` and `went_backward` measure every read.
  - The monitor reports a violation only for a tracked read, with Java's
    messages.
- **The demo**, in `rust/src/app/read_back.rs`: the port of Java's
  `ReadBackScenario`. The summary is computed from the same events as Java's
  `RunMetrics`: writes, reads, missed own writes, backward reads, held reads,
  stale reads, read ticks, finish, and the busiest server. `rust/src/main.rs`
  takes `read-back MODE [seen=on|off]`, with the last `seen=` winning, and
  the Raft options.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **The fixture:**
  `read-back-serializable-seen-regions-abbaa-far8.trace` is identical on the
  first run.
- **Spot checks:** before the tests were written, twelve other `read-back`
  command lines matched the jar's output and exit code. They covered each
  mode with and without `seen=on`, faults, regions, a lease, and the
  refusals.
- **`cargo test --release` in `rust/`:** 377 unit tests, 19 of them new.
  - 11 in `rust/src/consensus/tests/seen.rs`, from Java's `SeenTest`, with the
    same schedules and expected lines:
    - holding a serializable read until the server has applied what its
      client saw, and holding reads after a recovery;
    - losing a held read in a crash;
    - a new leader that confirms a local read first;
    - a transferring leader that answers with its target;
    - a held read that outlives its leader's step-down;
    - a deposed leader that serves a local read by ReadIndex, and a leader
      under lease that does the same;
    - successes and keep-alive successes that name their index only when the
      request carried `seen`;
    - the monitor's hand-built traces, including a read judged by its earlier
      attempt and a client's out-of-order acknowledgements;
    - the values' text, validation, identity, order, and policy builders.
  - 1 in `rust/src/consensus/client_tests.rs`: a tracking client sends the
    highest index any answer gave it, and its keep-alives carry it with and
    without retries.
  - 6 in `rust/src/app/read_back_tests.rs`, from Java's
    `ReadBackScenarioTest` and the property of `SeenTest`:
    - read ticks at the leader, `24f + 144` and `72f + 48`;
    - serializable reads that miss their client's writes, 3 and 5;
    - with `seen=on`, the same reads held instead, 3 holds and 101 read ticks;
    - `read-index` and `follower` give the same trace with and without
      `seen=on`, once `seen=` and `index=` are removed;
    - a deposed leader holding a tracked local read five times in a real
      cluster;
    - the property over five configurations and four seeds with a crash and
      a partition. No tracking client misses its own write or goes back, and
      the FIFO client's reads see every earlier write.
  - 65 parity tests, 3 of them new: the fixture; `seen=off` after `seen=on`
    and the scenario name; and the refusals, including `seen=` where only
    `read-back` takes it.
  - Not ported: the laboratory's and scripts' `seen=on`. They come with the
    laboratory (ADR-0041).
- **Mutation probes:**
  - Answering a `LOCAL` query at once whatever its client had seen makes 3
    tests fail.
  - Not linking an answer to the attempt it answered makes 2 tests fail.
  - With the code restored, everything passes. The sweep's binary was built
    after, before an edit to doc comments only.
- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported.
- **`cargo fmt --check`:** clean.
- **Differential runs against the Java jar:** 1333 lines, 2 intended
  mismatches; see [Sweep results](#sweep-results).
- **`java tools/Chronos.java verify`:** not re-run for this commit. Nothing
  under `src/` or `tools/` changed since it last passed.

### Sweep results

`diff21.sh`, on a binary pinned after a clean `cargo build --release`,
against `build/chronos.jar` (Temurin 25.0.5.1): **1333 lines compared, 2
mismatches**. Each line compares stdout, stderr, and the exit code. The lines
cover:

- `read-back serializable`, `read-back follower`, and `read-back read-index`,
  each with `seen=on`, `seen=off`, and neither, and each of those with no
  option, `prevote=on`, `checkquorum=on`, both, `leasevote=on`, `snapshot=4`,
  `snapshot=4 chunk=2 anchor=on`, `batchreads=on`, `expiry=60`, and
  `lease=1100 prevote=on`;
- for each of those, seeds 0, 7, and -5 with no faults, jitter 1 and loss 50,
  and jitter 3 and loss 150; `drift=300` with faults; and `regions=abbaa` at
  `far=2` and 8, with and without faults;
- `read-back serializable seen=on` on seeds 1 to 12 at loss 300, and again
  with `regions=aabbb far=6` at loss 200;
- `seen=` given twice, the last one winning;
- thirteen other demos as a regression check (`replicate`, `readers` in two
  modes, `pipeline 4` with and without `fifo=on`, `sessions` in two variants,
  `drift lease 100`, `client exactly-once`, `handover transfer`, `stale-read
  local`, `membership add`, and `catch-up wide=on snapshot=8 chunk=4
  bandwidth=2`), each on seeds 0 and 9 with faults and once without;
- the refusals of `read-back` with no mode, `local` and `lease` as modes,
  `seen=yes`, an unknown option, and `seen=on` given to `readers`.

The two mismatches are intended: `read-back serializable seen=on disk=4` and
`power-loss writes`. Java runs them, and Rust refuses them (exit 2) until
v1.27's milestone.

## Findings and limitations

- GitHub CI still cannot confirm this. Both jobs are refused before starting
  by the account's billing block (see the
  [R3 journal](2026-12-14-r3-rust-raft.md)).
- The finite differential runs are evidence, not proof of equivalence.
- Plans' `metrics seen` and the laboratory's `seen=on` come with the
  experiment runner and the laboratory.

## Student explain-back

Not assessed. The Rust port is not part of the defense material (ADR-0041).

## Next session

R22: disk faults (v1.27,
[ADR-0038](../05-decisions/0038-disks-and-lost-writes.md): `power-loss`, `disk=`,
`persist=`, `torn=`). v1.26's time axis belongs to the laboratory.
