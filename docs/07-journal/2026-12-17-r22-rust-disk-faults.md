---
title: "2026-12-17 — R22: disk faults in Rust"
type: journal
status: verified
created: 2026-12-17
updated: 2026-12-17
tags: [chronos]
---

# 2026-12-17 — R22: disk faults in Rust

## Intent

R22 continues the R series the owner authorized without asking before each
milestone ([ADR-0041](../05-decisions/0041-rust-port.md)). It ports v1.27,
disk faults ([ADR-0038](../05-decisions/0038-disks-and-lost-writes.md)): the
options `disk=TICKS`, `persist=first|later`, and `torn=on|off` for every Raft
demo, and the `power-loss` demo. With a disk, what a server must remember is
durable only once its disk has synced it. A crash loses the writes that were
not synced yet.

With this milestone every demo and every demo option runs in Rust. The parity
targets are Java's three golden traces:

- `power-loss-writes.trace`;
- `power-loss-writes-later.trace`;
- `power-loss-election-later-seed1.trace`.

## Changes and rationale

- **The disk**, in the new `rust/src/consensus/disk.rs`, ported from Java's
  `Disk`, `DiskImage`, and `DiskWrite`:
  - A `Write` is one durable change: a term and vote, an appended entry, a
    truncation, or an installed snapshot.
  - An `Image` is what a disk holds. `after` applies writes to it with Java's
    checks and messages.
  - A `Disk` keeps the synced image and the writes pending since. `restore`
    keeps a prefix of the pending writes, and the rest are lost.
- **Values**, in `rust/src/consensus/values.rs`: two new notes, with the Java
  records' checks.
  - `DiskRestored` records what a recovering server kept and lost, and the
    term, vote, and last index it starts from.
  - `Halted` gives the reason a server stopped.
  - `is_ported` now accepts `disk_delay`, `persist_later`, and `torn_writes`.
- **Servers**, in `rust/src/consensus/node.rs`:
  - Every change to the term and vote, the log, truncations, and snapshots is
    also a write to the disk. The first write since the last sync starts the
    `sync` timer, due `disk=` ticks later.
  - Persisting first (`persist=first`, the default), a server holds what it
    sends in an outbox while its disk is dirty, and releases it, in order, at
    the sync.
  - A leader counts itself toward a commit only for entries it has synced. A
    candidate's own vote counts only once synced, and at that sync a candidate
    with a majority becomes leader.
  - A crash restores the disk's image and observes `DiskRestored`. With
    `torn=on` it keeps a prefix of the unsynced writes, drawn from the
    server's disk stream.
  - With `persist=later` a server answers at once. Two checks that lost
    writes can reach then stop the server instead of failing the run: two
    leaders in one term, and a truncation below the commit index. The new
    error `Error::Impossible` carries these to `guarded`, which halts the
    server. A halted server cancels its timers, observes `Halted`, and stays
    down, even through recovery.
- **The monitor**, in `rust/src/consensus/invariants.rs`: a `DiskRestored`
  server is checked again from its disk's term and vote. A halt is reported
  as a violation, `halted: REASON`.
- **The cluster**, in `rust/src/consensus/cluster.rs`: a crashed server's log
  and snapshot index come from its disk.
- **The demo**, in `rust/src/app/power_loss.rs`: the port of Java's
  `PowerLossScenario`, with the variants `writes` and `election`.
  - Every server loses power together, either right after the leader applies
    the third write or after the first leader is observed. Power is back 20
    ticks later.
  - The disk is 4 ticks unless `disk=` names another, and `disk=0` is refused
    with Java's message.
  - The summary line is computed as Java's.
- **Options**, in `rust/src/app/raft.rs` and `rust/src/main.rs`: `disk=`,
  `persist=`, and `torn=` are no longer refused as unported. `power-loss`
  takes the Raft options.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **The fixtures:** all three are identical on the first run.
- **Spot checks against the jar**, before the tests were written:
  - 60 command lines with no differences, covering both variants, each
    persist mode, torn writes, faults, and the other demos with a disk;
  - six runs that report violations, whose violations are identical to
    Java's;
  - the refusal messages of `power-loss`.
  - No power-loss run on seeds 0 to 400 halted, so the unit tests cover halts.
- **`cargo test --release` in `rust/`:** 406 unit tests, 29 of them new.
  - 23 in `rust/src/consensus/tests/disk.rs`, from Java's `DiskTest`, with the
    same schedules and expected lines. The test of the `with` builders' detail
    is not ported. The tests cover:
    - the disk and image values;
    - the outbox gate;
    - a leader that counts only synced entries, and a lone candidate's vote;
    - lost and torn writes;
    - halts at two leaders in a term and at a committed truncation;
    - the monitor after a restore.
  - 1 more in that file for the notes' text and checks.
  - 6 in `rust/src/app/power_loss_tests.rs`, from Java's
    `PowerLossScenarioTest`.
  - Two existing tests changed. The truncation test now expects
    `Error::Impossible`, and the `is_ported` test asserts that the disk is
    ported.
  - 70 parity tests, 5 of them new: the three fixtures, `power-loss`'s option
    checks, and a disk for every Raft demo. Sixteen expectations that a disk
    option is refused as unported were removed.
- **Mutation probes:** with each change, then the code restored:

  | Mutation | Failing tests |
  |---|---|
  | No outbox gate | 12 |
  | A leader counting unsynced entries | 4 |
  | No torn writes | 3 |
  | No halt | 4 |
  | A lone candidate's vote counted at once | 4 |

  Everything passes once the code is restored. The sweep's binary was built
  before two edits to module doc comments only.
- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported.
- **`cargo fmt --check`:** clean.
- **Differential runs against the Java jar:** 2702 lines, no mismatches; see
  [Sweep results](#sweep-results).
- **`java tools/Chronos.java verify`:** not re-run for this commit. Nothing
  under `src/` or `tools/` changed since it last passed.

### Sweep results

`diff22.sh`, on a binary pinned after a clean `cargo build --release`,
against `build/chronos.jar` (Temurin 25.0.5.1): **2702 lines compared, 0
mismatches**. Each line compares stdout, stderr, and the exit code. The lines
cover:

- `power-loss writes` and `power-loss election`, each with nine disk settings
  (none, `persist=first`, `persist=later`, `torn=on`, `persist=later torn=on`,
  `disk=1`, `disk=8 persist=later`, `disk=12 persist=later torn=on`, and
  `disk=2 torn=on`);
- each of those with nine option sets (none, `prevote=on`, `checkquorum=on`,
  `leasevote=on`, `snapshot=4`, `snapshot=2 chunk=2 anchor=on`, `expiry=60`,
  `lease=1100 prevote=on`, and `batchreads=on`);
- each of those on seeds 0, 1, 7, and -5 with no faults, jitter 1 and loss 50,
  and jitter 3 and loss 150, and once each with `drift=300` and with
  `regions=abbaa far=8`, both with faults;
- both variants with `persist=later`, with and without `torn=on`, on seeds 1
  to 40 at jitter 3 and loss 150;
- twenty other demos (`raft`, `replicate`, `stale-leader`, both `partition`
  placements, two `client` modes, `stale-read read-index`, two `handover`
  variants, `catch-up` with chunks, two `membership` changes, `pipeline 4
  fifo=on`, two `readers` modes, `read-back serializable seen=on`, two
  `sessions` variants, and `drift lease 100`), each with `disk=3`, `disk=3
  persist=later`, `disk=3 persist=later torn=on`, and `disk=6 torn=on`, on
  seeds 0 and 9 with faults and once without;
- the refusals: `power-loss` with no variant or an unknown one, `disk=0`,
  `disk=-1`, bad `persist=` and `torn=` values, a bad seed, an unknown option,
  `persist=` or `torn=` without a disk, and repeated options.

No mismatch was expected: nothing these demos take is unported any more.

## Findings and limitations

- GitHub CI still cannot confirm this. Both jobs are refused before starting
  by the account's billing block (see the
  [R3 journal](2026-12-14-r3-rust-raft.md)).
- The finite differential runs are evidence, not proof of equivalence.
- Halts are checked only by the unit tests: no demo run that was tried
  reaches one.
- Plans' `disk=` and `metrics disk`, and the laboratory's disk options, come
  with the experiment runner and the laboratory.

## Student explain-back

Not assessed. The Rust port is not part of the defense material (ADR-0041).

## Next session

R23: the experiment runner (`experiment`, `timeline`, `report`). It also
brings v1.14's `series confirmed` and v1.20's `series committing`. Then the
script, render, axis, lab, record, and replay commands.
