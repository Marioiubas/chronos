---
title: "2026-12-17 — R14: one probe round for many reads in Rust"
type: journal
status: verified
created: 2026-12-17
updated: 2026-12-17
tags: [chronos]
---

# 2026-12-17 — R14: one probe round for many reads in Rust

## Intent

The owner agreed to continue with R14
([ADR-0041](../05-decisions/0041-rust-port.md)): one probe round for many
reads (v1.16,
[ADR-0027](../05-decisions/0027-one-probe-round-for-many-reads.md),
`batchreads=on`). Without batching, a leader starts a probe round for every
ReadIndex read it serves. With batching, reads that arrive while a round is
outstanding wait and share the next round. The parity targets are the two
fixtures for this option:

- `readers-read-index-batchreads.trace`, reads at the leader;
- `readers-follower-batchreads.trace`, follower reads whose read-index
  requests reach the leader.

## Changes and rationale

- **Servers**, in `rust/src/consensus/node.rs`, as `RaftNode` does it:
  - a new list, `awaiting_round`, holds the reads that wait for the next
    round;
  - `serve` now hands its reads to `probe_or_queue`:
    - with `batchreads=on` and a round outstanding, it first judges that round
      again with `confirm_reads`. The membership may have shrunk since the
      round's last echo;
    - if a round is still outstanding, the new reads join `awaiting_round`;
    - otherwise they start a round of their own, as before;
  - once every read of the outstanding round is confirmed, `confirm_reads`
    starts the next round for the waiting reads. The list is taken first,
    because a round can be confirmed at once (a single-member cluster);
  - a leader that steps down refuses the waiting reads with the others;
  - a recovering server starts with no waiting reads.
- **Options:** `batchreads=on` now runs in every Raft demo
  (`RaftConfig::is_ported` and the option filter in `rust/src/app/raft.rs`).
- **Tests:** the refusal tests that used `batchreads=on` as their example of
  an unported option now use `anchor=on` (ADR-0034), which is still to come.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **The two fixtures:** identical.
- **`cargo test --release` in `rust/`:**
  - 285 unit tests. The 2 new ones, in `rust/src/app/readers_tests.rs`, are:
    - without faults, every batched read completes and none is stale, at the
      leader and at followers;
    - over 8 seeds and loss up to 300 per mille, no batched read is stale,
      every value matches the log, and no invariant is violated.
  - 51 parity tests. The 2 new ones are the fixtures.
- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported.
- **`cargo fmt --check`:** clean.
- **Differential runs against the Java jar:** see
  [Sweep results](#sweep-results).
- **`java tools/Chronos.java verify`:** not re-run for this commit. Nothing
  under `src/` or `tools/` changed since it last passed.

### Sweep results

- **R14 sweep, 2,902 command lines:**
  - 23 demo variants: both `readers` modes, both `stale-read` modes, `raft`,
    `replicate`, `stale-leader`, both `partition` placements, two `client`
    modes, three `handover` variants, `catch-up`, two `membership` variants,
    `pipeline 4`, both `sessions` variants, and three `drift` runs;
  - each with nine option sets: `batchreads=on` alone, `batchreads=off`, and
    `batchreads=on` with `prevote=on`, `checkquorum=on`, both, `snapshot=4`,
    `leasevote=on lease=1100`, `expiry=40`, and `drift=200`;
  - each under 4 seeds and three fault mixes up to `jitter=10 loss=500`,
    without faults, and in regions;
  - plus invalid values and options combined with ones still to come.
- 2,895 matched in stdout, stderr, and exit status. The other 7 are:
  - 6 runs of `handover crash seed=0 jitter=10 loss=500`, with and without
    batching, that fail in both programs. Stdout and the message are the
    same; only Java's exception class differs;
  - the intended refusal of `anchor=on` (ADR-0034), which Java runs.
- **Earlier sweeps, run again on the final binary.** The `batchreads=on`
  refusals are gone:
  - R3: 137 lines, 0 mismatches;
  - R4: 295 lines, 0 mismatches;
  - R5: 350 lines, 0 mismatches;
  - R6: 336 lines, 0 mismatches;
  - R7: 259 lines, 0 mismatches (2 before);
  - R8: 462 lines, 5 mismatches (8 before). These are the 3 automatic
    transfer variants (v1.22) and the 2 runs that fail in both programs;
  - R9: 875 lines, its 4 ADR-0034 refusals;
  - R10: 1,009 lines, 3 mismatches (4 before): `add-ahead`, `replace`, and
    `replace-joint` (v1.21);
  - R11: 1,262 lines, 2 mismatches (3 before): `fifo=on` (v1.17) and
    `readers serializable` (v1.24);
  - R12: 689 lines, 3 mismatches (4 before): `retried=on` and
    `maxsessions=N` (v1.19);
  - R13: 1,935 lines, 1 mismatch (2 before): `anchor=on`.

## Findings and limitations

- GitHub CI still cannot confirm this. Both jobs are refused before starting
  by the account's billing block (see the
  [R3 journal](2026-12-14-r3-rust-raft.md)).
- The finite differential runs are evidence, not proof of equivalence.
- The probe-round count is used only through the trace. The experiment
  column (`metrics rounds`) comes with the experiment runner.

## Student explain-back

Not assessed. The Rust port is not part of the defense material (ADR-0041).

## Next session

R15: FIFO client order (v1.17,
[ADR-0028](../05-decisions/0028-fifo-client-order.md), `fifo=on`).
