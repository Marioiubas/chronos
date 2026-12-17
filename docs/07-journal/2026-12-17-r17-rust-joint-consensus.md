---
title: "2026-12-17 — R17: catching up ahead and joint consensus in Rust"
type: journal
status: verified
created: 2026-12-17
updated: 2026-12-17
tags: [chronos]
---

# 2026-12-17 — R17: catching up ahead and joint consensus in Rust

## Intent

R17 continues the R series the owner authorized without asking before each
milestone ([ADR-0041](../05-decisions/0041-rust-port.md)). It ports catching
up ahead and joint consensus (v1.21,
[ADR-0032](../05-decisions/0032-joint-consensus-and-catch-up-ahead.md)):

- `membership add-ahead`: a spare is caught up ahead of its addition, so the
  addition is ready at once;
- `membership replace`: two members replaced one server at a time, by four
  single-server changes;
- `membership replace-joint`: the same two members replaced in one joint
  change, through C_old,new and then C_new.

The parity targets are Java's three golden traces for these variants:
`membership-add-ahead.trace`, `membership-replace.trace`, and
`membership-replace-joint.trace`.

## Changes and rationale

- **Values**, in `rust/src/consensus/values.rs`:
  - `Membership` gains its two halves (`incoming`, `outgoing`),
    `joint_with(target)`, `Membership::joint(incoming, outgoing)` with Java's
    refusals, and `leaving()`, the C_new that follows C_old,new;
  - `MembershipChange` gains `JointChange(target)`, built by
    `MembershipChange::joint`, which refuses an empty or joint target. It
    prints as `JointChange[target=...]`. Since it now holds a membership, it
    is `Clone` rather than `Copy`, and `server()` gave way to `named()`, the
    servers a change names;
  - `CatchUpRefusal` (`NOT_LEADER`, `NO_CHANGE`), the notes `CatchUpStarted`
    and `CatchUpRejected`, and the input `CatchUp[server=nX]`.
- **Servers**, in `rust/src/consensus/node.rs`, as Java's `RaftNode`:
  - a leader keeps the servers it is catching up ahead. A crash, a recovery,
    or a step-down forgets them;
  - `CatchUp` starts sending a spare entries at once, with no deadline. It is
    refused for a member, the leader itself, a server already caught up, or
    by a non-leader;
  - a change catches up every server it adds, and its round waits on the
    slowest. A change that adds no server, or whose servers already hold the
    round's target, is ready at once;
  - a server caught up ahead stays a learner after an aborted addition. It
    stops being one when a configuration that holds it is appended;
  - once C_old,new commits, the leader appends C_new, also for a joint
    configuration it inherited. A leader outside C_new steps down when C_new
    commits. While the configuration is joint, every other change and every
    transfer is refused `BUSY`.
- **The demo**, in `rust/src/app/membership.rs`:
  - spares per variant. `replace` and `replace-joint` have two, and the
    joint target is the spares with the leader;
  - `add-ahead` catches the spare up at t=60 and asks for its addition 100
    ticks later;
  - `replace` asks for one step at a time, tick by tick, and asks again 40
    ticks after a step that did not finish;
  - each replaced server is stopped once its removal commits;
  - the summary gains `ahead=` for `add-ahead` and `stopped=` for the two
    replacements. A joint change is labelled `joint-n1+n4+n5`.
- **The command line**, in `rust/src/main.rs`: the three variants are no
  longer refused. Options of later milestones still are.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **The fixtures:** all six membership fixtures are identical: `add`,
  `remove`, `remove-leader`, `add-ahead`, `replace`, and `replace-joint`.
- **`cargo test --release` in `rust/`:**
  - 321 unit tests. The 15 new ones, in
    `rust/src/consensus/tests/joint.rs`, port cases of Java's
    `JointConsensusTest` with the same schedules and expected lines:
    - the values: joint majorities need both halves, and the refusals;
    - a joint change catches up, then commits both configurations;
    - it waits on its slowest learner;
    - one that adds no server is ready at once;
    - a joint candidate needs both majorities and completes the change;
    - one with only the new majority loses;
    - a leader outside the new membership steps down once it commits;
    - nothing else starts during the joint phase, also for an heir;
    - an heir refuses changes until its own C_new commits;
    - an inherited uncommitted entry still makes a change wait;
    - a server caught up ahead is ready at once;
    - a recovered leader forgets its learners;
    - a catch-up ahead has no deadline and ends with the leadership;
    - a server of the old half stands during the joint phase;
    - snapshots and truncations keep the joint configuration.
  - The demo's safety sweep in `rust/src/app/membership_tests.rs` now runs
    all six variants under every option set and seeds 1 to 3. The cluster
    size test runs them on 3 and 7 servers.
  - 57 parity tests. The three new ones are the fixtures. The refusal of
    `replace-joint` is gone from the membership options test.
  - Not ported as unit tests: Java's fault sweep over every configuration
    (`jointChangesStaySafeUnderFaultsInEveryConfiguration`), the cut between
    the halves (`decisionsNeedBothHalvesAcrossACut`), PreVote in a joint
    configuration, the automatic transfer cases (ADR-0033, R18), and the
    snapshot installation cases. The differential sweep covers the joint
    variants with PreVote, CheckQuorum, the vote lease, snapshots, faults,
    and regions.
- **A mutation probe:** not leaving the joint configuration when C_old,new
  commits makes four of the new tests fail. With the code restored, they pass.
- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported.
- **`cargo fmt --check`:** clean.
- **Differential runs against the Java jar:** see
  [Sweep results](#sweep-results).
- **`java tools/Chronos.java verify`:** not re-run for this commit. Nothing
  under `src/` or `tools/` changed since it last passed.

### Sweep results

`diff17.sh`, on a binary pinned after a clean `cargo build --release`,
against `build/chronos.jar` (Temurin 25.0.5.1): **1,071 lines compared, 2
mismatches**. Each line compares stdout, stderr, and the exit code. The lines
cover:

- all six membership variants, under no options, `prevote=on`,
  `checkquorum=on`, both, `leasevote=on`, and `leasevote=on` with each of the
  others, with `snapshot=0` and `snapshot=3`;
- seeds 0, 7, and 42 with no faults, jitter 3 and loss 150, and jitter 10 and
  loss 500; `drift=300`; `regions=abbaa far=8` and `regions=aabbb far=30`
  with faults;
- per variant, seeds 1, -5, and 99 with light faults, `lease=1100` with
  `batchreads=on`, `leasevote=on lease=1100 snapshot=4`, `batchreads=on`, and
  `drift=900`;
- the demo's refusals, and options of later milestones.

The two mismatches are intended: `membership replace-joint anchor=on` and
`membership replace disk=4`. Java runs them, and Rust refuses `anchor=on`
and `disk=4` (exit 2) until v1.23's and v1.27's milestones.

## Findings and limitations

- All six fixtures matched before any of the new unit tests were written.
  The tests then passed on their first run. They were written from Java's
  schedules, not from the Rust output.
- GitHub CI still cannot confirm this. Both jobs are refused before starting
  by the account's billing block (see the
  [R3 journal](2026-12-14-r3-rust-raft.md)).
- The finite differential runs are evidence, not proof of equivalence.
- The laboratory's membership controls (v1.15) and the joint change in plans
  come with the laboratory and the experiment runner.

## Student explain-back

Not assessed. The Rust port is not part of the defense material (ADR-0041).

## Next session

R18: transfers to an automatic target (v1.22,
[ADR-0033](../05-decisions/0033-automatic-transfer-target.md),
`handover auto`, `down-target`, `down-auto`).
