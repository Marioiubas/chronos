---
title: "2026-12-16 — R13: lease reads in Rust"
type: journal
status: verified
created: 2026-12-16
updated: 2026-12-16
tags: [chronos]
---

# 2026-12-16 — R13: lease reads in Rust

## Intent

The owner agreed to continue with R13
([ADR-0041](../05-decisions/0041-rust-port.md)): lease reads with clocks that
drift (v1.13, [ADR-0024](../05-decisions/0024-lease-reads.md)). A leader that
a majority heard from recently answers reads at once, timed by its own clock.
The parity targets are the `drift` demo's four fixtures:

- `drift-lease-100.trace` and `drift-lease-1000.trace`;
- `drift-lease-1000-drift300.trace`, under drawn clock rates (ADR-0029);
- `drift-lease-followers-4000.trace`, the fault on every other server's clock
  (`clock=followers`, ADR-0029).

The network's drifting clocks were already ported in R2. ADR-0029's
correction to the vote rule was already ported with the Raft core in R3. So
all four fixtures belong to this milestone.

## Changes and rationale

- **Values**, in `rust/src/consensus/values.rs`:
  - a query's answer (`QueryReply`) and the client's note (`QueryAnswered`)
    may say `lease=true`, checked and printed as Java does;
  - `RaftConfig::lease_ticks`: the election timeout times 1000 over the
    bound, 18 ticks for the demo's bound of 1100;
  - `lease=B` now runs in every Raft demo.
- **Servers**, in `rust/src/consensus/node.rs`, as `RaftNode` does it:
  - with a lease bound, every broadcast starts a new probe round. The round's
    start is the leader's own clock reading;
  - each echo extends the lease. The lease ends `lease_ticks` after the
    start of the latest round a majority echoed;
  - a `LEASE` read is answered at once while the leader's own clock is before
    that end. Otherwise it is served like a ReadIndex read, with a round;
  - becoming leader clears the lease. Starting a transfer gives it up for
    the rest of the term.
- **Clients**, in `rust/src/consensus/client.rs`: a client may read in
  `LEASE` mode. It copies the reply's `lease` mark into its note.
- **Reads**, in `rust/src/consensus/reads.rs`: a request in an expired
  session no longer counts as executed when judging reads, as in Java's
  `EntryApplied.executed()`. This was missed in R12 and had no effect there:
  that demo has no reads.
- **The demo**, a new `rust/src/app/drift.rs`, ported from `DriftScenario`:
  - `drift lease|read-index RATE [clock=leader|followers]`, with Java's
    checks in Java's order;
  - the vote lease is added when no vote rule is named, and a bound of 1100
    when none is named;
  - the rate check accounts for `drift=`.
- **Monitor:** no change. A stale lease read was already a violation: the
  linearizability check covers every mode but `LOCAL` and `SERIALIZABLE`.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **The four fixtures:** identical.
  - In `drift-lease-100`, the leader's clock runs at a tenth of true time.
    Eight of its lease reads are stale, and both programs report the same 8
    violations.
- **`cargo test --release` in `rust/`:**
  - 283 unit tests. The 6 new ones are:
    - the lease values' printed forms and checks;
    - `leasing` and the lease length;
    - the rate and clock checks;
    - exact clocks: every lease read is answered under the lease and none
      is stale;
    - a slow leader clock breaks lease reads but not ReadIndex reads;
    - fast follower clocks make the leader fall back to rounds.
  - One client test changed: `LEASE` was refused as not yet ported and is
    now accepted.
  - 49 parity tests. The 5 new ones are the four fixtures and the demo's
    option errors and refusals.
- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported.
- **`cargo fmt --check`:** clean.
- **Differential runs against the Java jar:**
  - 1,935 command lines:
    - `drift lease` and `drift read-index` at rates 1000, 950, 500, 250,
      and 100, each with seven option sets (none, `prevote=on`,
      `checkquorum=on`, both with `lease=1500`, `lease=2000`, `snapshot=4`,
      and `expiry=40`);
    - each under 5 seeds and four fault mixes up to `jitter=10 loss=500`,
      plus drift and regions;
    - `clock=followers` at rates 1100, 2000, and 4000, with and without
      faults and drift;
    - `lease=B` with every earlier demo, with and without faults and drift;
    - invalid command lines.
  - 1,933 matched in stdout, stderr, and exit status.
  - The other 2 are the intended refusals, both of which Java runs:
    `batchreads=on` (ADR-0027) and `anchor=on` (ADR-0034).
  - The earlier sweeps ran again on the final binary, with the same counts as
    after R12:
    - R3: 137 lines, 0 mismatches;
    - R4: 295 lines, 0 mismatches;
    - R5: 350 lines, 0 mismatches;
    - R6: 336 lines, 0 mismatches;
    - R7: 259 lines, its 2 `batchreads=on` refusals;
    - R8: 462 lines, 8 mismatches. These are 3 `batchreads=on` refusals,
      the 3 automatic variants, and the 2 runs that fail in both programs,
      where only Java's exception class differs;
    - R9: 875 lines, its 4 ADR-0034 refusals;
    - R10: 1,009 lines, its 4 refusals;
    - R11: 1,262 lines, its 3 refusals;
    - R12: 689 lines, its 4 refusals.
- **`java tools/Chronos.java verify`:** not re-run for this commit. Nothing
  under `src/` or `tools/` changed since it last passed.

## Findings and limitations

- GitHub CI still cannot confirm this. Both jobs are refused before starting
  by the account's billing block (see the
  [R3 journal](2026-12-14-r3-rust-raft.md)).
- The finite differential runs are evidence, not proof of equivalence.
- The lease metrics are used only by the demo's summary. The experiment
  columns (`metrics lease`, `metrics clocks`) come with the experiment
  runner.
- v1.14 (`series confirmed`) and v1.15 (membership controls in the
  laboratory) change no demo command. They come with the experiment runner
  and the laboratory.

## Student explain-back

Not assessed. The Rust port is not part of the defense material (ADR-0041).

## Next session

R14: one probe round for many reads (v1.16,
[ADR-0027](../05-decisions/0027-one-probe-round-for-many-reads.md), `batchreads=on`).
