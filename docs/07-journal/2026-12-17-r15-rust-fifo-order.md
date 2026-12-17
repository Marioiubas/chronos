---
title: "2026-12-17 — R15: FIFO client order in Rust"
type: journal
status: verified
created: 2026-12-17
updated: 2026-12-17
tags: [chronos]
---

# 2026-12-17 — R15: FIFO client order in Rust

## Intent

The owner asked to continue through the rest of the R series without asking
before each milestone ([ADR-0041](../05-decisions/0041-rust-port.md)). R15 is
FIFO client order (v1.17,
[ADR-0028](../05-decisions/0028-fifo-client-order.md), `fifo=on`). A client
with several writes in flight may see them run in another order than it
issued them. With FIFO order, each write names the one before it, and a leader
holds a write back until that one is in its log. The parity targets are the
two fixtures for this option:

- `pipeline-4-fifo.trace`, without jitter;
- `pipeline-4-fifo-jitter2.trace`, seed 1 with jitter 2, where leaders hold
  5 write copies.

## Changes and rationale

- **Values**, in `rust/src/consensus/values.rs`:
  - `RequestId` gains `after`, the number of the client's previous write, with
    Java's checks: it is below the request's number, and the floor is from 1
    to it. It prints as `, after=N`, only when set;
  - `identity()` drops it, and `predecessor()` names that write;
  - `ClientRequest` carries `after` too, and a keep-alive may not name one;
  - a new note, `RequestHeld`, which only a write that names another may make.
- **Sessions**, in `rust/src/consensus/sessions.rs`: `done` says whether the
  state machine has a record of a request, because it ran or because its
  number is below its session's floor.
- **Servers**, in `rust/src/consensus/node.rs`, as `RaftNode` does it:
  - a leader looks for a write's predecessor in its log after the snapshot,
    in any term, and in its sessions;
  - if it is missing, the write is held, keyed by the predecessor. A newer
    copy replaces an older one;
  - appending a request appends the chain of writes held behind it, then
    replicates once;
  - a leader that steps down refuses its held writes with no hint. One that
    starts a transfer refuses them with the target as hint. A crash loses
    them.
- **Clients**, in `rust/src/consensus/client.rs`:
  - `ClientPolicy::with_fifo`, refused outside exactly-once;
  - every send works out the predecessor afresh: the previous write, skipping
    reads, while it is still outstanding;
  - a client that registers again resends its outstanding operations in issue
    order;
  - with FIFO order, a success for a number from before its current session
    completes nothing.
- **Monitor**, in `rust/src/consensus/invariants.rs`: an incarnation runs a
  write that names another only after it ran that one.
- **The demo:** `pipeline WINDOW fifo=on`. The scenario's name ends in
  `-fifo`, and the summary adds `fifo=on` and `held=N`.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **The two fixtures:** identical.
- **`cargo test --release` in `rust/`:**
  - 291 unit tests. The 6 new ones are:
    - the values' printed forms and checks, and `RequestHeld`;
    - the monitor catches a write run before the one it names, and accepts
      the right order;
    - the policy refuses FIFO order outside exactly-once;
    - over three configurations, three windows, three fault mixes up to
      `jitter=5 loss=300`, and 6 seeds, FIFO clients never reorder their
      writes, no invariant is violated, and some writes are held;
    - without jitter, FIFO order holds nothing and finishes when the plain run
      does;
    - a scripted client names its outstanding predecessor, skips reads, names
      none once the predecessor succeeded, and never names one with a window
      of 1.
  - 53 parity tests. The 2 new ones are the fixtures. The option-error test
    now uses `anchor=on` as its example of an option still to come.
- **A mutation probe:** a leader that never holds a write makes the
  reordering test fail at window 2, seed 1, jitter 2. With the code restored,
  it passes.
- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported.
- **`cargo fmt --check`:** clean.
- **Differential runs against the Java jar:** see
  [Sweep results](#sweep-results).
- **`java tools/Chronos.java verify`:** not re-run for this commit. Nothing
  under `src/` or `tools/` changed since it last passed.

### Sweep results

- **R15 sweep, 1,926 command lines:**
  - `pipeline` at windows 1, 2, 3, 4, and 8;
  - each with twelve option sets: `fifo=on` alone, `fifo=off`, and `fifo=on`
    with `prevote=on`, `checkquorum=on`, both, `snapshot=4`,
    `leasevote=on`, `expiry=40`, `drift=200`, `batchreads=on`,
    `leasevote=on lease=1100`, and `snapshot=3 prevote=on`;
  - each under 6 seeds and five fault mixes up to `jitter=10 loss=500`,
    without faults, and in regions;
  - plus invalid values, `fifo=` given twice (the last wins in both), and
    options still to come.
- 1,925 matched in stdout, stderr, and exit status. The other 1 is the
  intended refusal of `anchor=on` (ADR-0034), which Java runs.
- **Earlier sweeps for the code R15 touched**, run again on the final binary:
  - R6, 336 lines: no mismatch;
  - R11, 1,262 lines: 1 mismatch, the intended refusal of `readers
    serializable` (ADR-0035). The `fifo=on` refusal R11 listed is gone, now
    that it runs;
  - R12, 689 lines: 3 mismatches, the intended refusals of `retried=on` and
    `maxsessions=N` (ADR-0030), which R16 ports.

## Findings and limitations

- GitHub CI still cannot confirm this. Both jobs are refused before starting
  by the account's billing block (see the
  [R3 journal](2026-12-14-r3-rust-raft.md)).
- The finite differential runs are evidence, not proof of equivalence.
- The only command that turns FIFO order on is `pipeline`. Its use in
  `lab` comes with the laboratory, and `metrics fifo` comes with the
  experiment runner.
- Resending in issue order after a new registration is ported, but no ported
  command exercises it yet. `sessions` with FIFO clients runs only from the
  laboratory.

## Student explain-back

Not assessed. The Rust port is not part of the defense material (ADR-0041).

## Next session

R16: sessions, continued (v1.19,
[ADR-0030](../05-decisions/0030-sessions-continued.md), `retried=on` and
`maxsessions=N`).
