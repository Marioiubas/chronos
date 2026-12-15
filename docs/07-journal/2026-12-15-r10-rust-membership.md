---
title: "2026-12-15 — R10: membership changes in Rust"
type: journal
status: verified
created: 2026-12-15
updated: 2026-12-15
tags: [chronos]
---

# 2026-12-15 — R10: membership changes in Rust

## Intent

The owner agreed to continue with R10
([ADR-0041](../05-decisions/0041-rust-port.md)): membership changes one server
at a time (v1.10,
[ADR-0021](../05-decisions/0021-membership-changes.md)), with the vote lease.
The parity targets are four of the `membership` demo's fixtures:
`membership-add.trace`, `membership-remove.trace`,
`membership-remove-leasevote.trace`, and `membership-remove-leader.trace`.
The other three, `add-ahead`, `replace`, and `replace-joint`, need catching up
ahead and joint consensus (ADR-0032, v1.21) and wait for that milestone.

## Changes and rationale

- **Values**, in `rust/src/consensus/values.rs`:
  - a log entry may carry a membership. Only a configuration entry (command
    `config`, no client request) may, with Java's check and message, and it
    prints `membership=...` only then;
  - `Membership` gains `with`, `without`, `differs_by_one`, and
    `may_change_to`, with Java's messages;
  - the change (`AddServer`, `RemoveServer`), its abort reasons (`TIMEOUT`,
    `LEADERSHIP_LOST`), and its refusals (`NOT_LEADER`, `BUSY`, `NO_CHANGE`,
    `LAST_MEMBER`);
  - the notes `MembershipAdopted`, `MembershipChangeStarted`,
    `MembershipChangeCommitted`, `MembershipChangeAborted`, and
    `MembershipChangeRejected`, printed as Java prints them. `EntryAppended`
    and `EntryApplied` print the membership last, when there is one;
  - a change reaches a server as scenario input, like a client command;
  - `RaftConfig::is_ported` now accepts the vote lease, so `leasevote=on`
    runs in every ported demo.
- **Servers**, in `rust/src/consensus/node.rs`, as `RaftNode` does it:
  - a configuration entry takes effect when it is appended. A server follows
    the membership of the last configuration entry in its log, else its
    snapshot's, else its bootstrap. It reloads it when its log is truncated
    and when it installs a snapshot;
  - a leader adds a server by catching it up first, as a learner, in rounds.
    A round lasts at most the minimum election timeout. A round finished
    within that makes the change ready. The tenth slow round, or a learner
    silent for a whole round, aborts the change with `TIMEOUT`;
  - the configuration entry is appended only once the change is ready and an
    entry of the leader's term has committed (the 2015 rule);
  - a removal is ready at once. The leader stops sending to the removed
    server. A leader that removes itself does not count itself and steps down
    once the change commits;
  - a leader refuses a change while another change or a transfer is under
    way, and a transfer during a change. It also refuses a change that
    changes nothing and the removal of the last member;
  - stepping down aborts the change with `LEADERSHIP_LOST`. A crash forgets it
    without a note.
- **The cluster** takes spares: servers that start with an empty membership
  and stand for nothing until a configuration entry makes them members.
- **The invariants** check the configuration discipline:
  - each configuration entry may follow the node's membership only by one
    server;
  - the node must have applied its previous configuration entry;
  - the node must have applied an entry of its own term.
  The final-log check now counts the membership of the highest applied
  configuration entry.
- **The timeline** follows each server's adopted membership.
- **The `membership` demo**, a new `rust/src/app/membership.rs`, ported from
  `MembershipScenario`. Its variants `add`, `remove`, and `remove-leader` run.
  The other three are refused as not yet ported, as are options of later
  milestones.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **The four fixtures:** identical on the first run.
- **`cargo test --release` in `rust/`:**
  - 254 unit tests; the 29 new ones are:
    - all 18 of `MembershipTest`, with Java's tick-by-tick expectations
      unchanged;
    - 5 from `RaftValuesTest`: the membership values, their printed forms,
      and the monitor's vote counting, configuration discipline, and
      committed membership. Java's null and field checks of the notes have no
      Rust form, because the notes are plain enum variants;
    - 6 from `MembershipScenarioTest`, for the three ported variants. They
      include `remove` with `prevote=on`, which has no fixture: Java expects
      final term 1, and Rust gives it.
  - 33 parity tests. The 5 new ones are the four fixtures and the demo's
    option errors and refusals. Three older refusal examples used
    `leasevote=on`, which now runs. They now use `expiry=60` and
    `batchreads=on`, which are still refused.
- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported.
- **`cargo fmt --check`:** clean.
- **Differential runs against the Java jar:**
  - 1,009 command lines: `membership add`, `remove`, and `remove-leader` with
    thresholds 0 and 3 and seven option sets (none, `prevote=on`,
    `checkquorum=on`, both, and `leasevote=on` alone and with each), each
    under 5 seeds and four fault mixes up to `jitter=10 loss=500`, plus drift
    and two region layouts; invalid options; and `leasevote=on` in every
    earlier ported demo.
  - 1,004 matched in stdout, stderr, and exit status.
  - The other 5 are the intended refusals: `add-ahead`, `replace`,
    `replace-joint`, `expiry=60`, and `batchreads=on`, which Java runs.
  - The earlier sweeps ran again on the final binary:
    - R3: 137 lines, 0 mismatches;
    - R4: 295 lines, 0 mismatches;
    - R5: 350 lines, 0 mismatches;
    - R6: 336 lines, its 3 `expiry=60` refusals;
    - R7: 259 lines, its 2 `batchreads=on` refusals;
    - R8: 462 lines, 8 mismatches, down from 89. Its 81 `leasevote=on`
      lines now match Java. The rest are 3 `batchreads=on` refusals, the 3
      automatic variants, and the 2 runs that fail in both programs, where
      only Java's exception class differs;
    - R9: 875 lines, its 4 ADR-0034 refusals.
- **`java tools/Chronos.java verify`:** not re-run for this commit. Nothing
  under `src/` or `tools/` changed since it last passed.

## Findings and limitations

- GitHub CI still cannot confirm this. Both jobs are refused before starting
  by the account's billing block (see the
  [R3 journal](2026-12-14-r3-rust-raft.md)).
- The finite differential runs are evidence, not proof of equivalence.
- A server does not yet leave a joint configuration once it commits. No joint
  configuration can arise before v1.21. If one were ever committed, the server
  would stop the run with a state error rather than act on it.
- The membership metrics of experiments (`metrics membership`) come with the
  experiment runner.

## Student explain-back

Not assessed. The Rust port is not part of the defense material (ADR-0041).

## Next session

R11: client features (v1.11,
[ADR-0022](../05-decisions/0022-client-features.md)), with the `pipeline`
demo's fixtures.
