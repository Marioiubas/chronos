---
title: "2026-12-17 — R18: transfers to an automatic target in Rust"
type: journal
status: verified
created: 2026-12-17
updated: 2026-12-17
tags: [chronos]
---

# 2026-12-17 — R18: transfers to an automatic target in Rust

## Intent

R18 continues the R series the owner authorized without asking before each
milestone ([ADR-0041](../05-decisions/0041-rust-port.md)). It ports transfers
to an automatic target (v1.22,
[ADR-0033](../05-decisions/0033-automatic-transfer-target.md)):

- `handover auto`: the leader chooses its own transfer target;
- `handover down-target`: the server after the leader goes down at the
  maintenance tick, and two minimum election timeouts later the leader of
  that tick is asked to transfer to it;
- `handover down-auto`: the same, but the leader chooses.

The parity targets are Java's golden traces `handover-auto.trace` and
`handover-down-auto.trace`. `down-target` has no fixture; the sweep compares
it with the Java jar.

## Changes and rationale

- **Values**, in `rust/src/consensus/values.rs`: the input `AutoTransfer`
  (printed `AutoTransfer[]`), `AutoTransferRefusal` (`NOT_LEADER`, `BUSY`,
  `NO_TARGET`), and the note `AutoTransferRejected[reason=...]`.
- **Servers**, in `rust/src/consensus/node.rs`, as Java's `RaftNode`:
  - a leader keeps when it last heard an `AppendReply` of its term from each
    server, a refusal included, and clears that when it is elected;
  - `AutoTransfer` is refused as a named transfer would be busy, or by a
    non-leader. Otherwise the leader chooses, once, among the members other
    than itself that it heard from within the minimum election timeout (a
    member not heard from counts from the election), the one with the
    highest match index. Ties go to the first after the leader in server
    order, wrapping around. Learners are not members, so none is chosen;
  - with no such member the request is refused `NO_TARGET`. Otherwise the
    chosen target runs as a named transfer (ADR-0019).
  - Java also counts a `SnapshotReply` as hearing from a member (ADR-0034).
    Rust has no `SnapshotReply` yet: it comes with chunked snapshots in R19.
- **The demo**, in `rust/src/app/handover.rs`:
  - the three variants are no longer refused;
  - a `down-` variant runs to the first leader at or after two minimum
    election timeouts past the maintenance tick, and asks that leader, which
    under loss may not be the first one;
  - a refused automatic request ends the wait, so the leader is crashed the
    next tick;
  - the summary adds `down=SERVER@TICK` for the `down-` variants.
- **The monitor** already checked that a transfer's target is another member
  of the leader's membership (ported with R10). Nothing changed there.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **The fixtures:** `handover-auto.trace` and `handover-down-auto.trace` are
  identical.
- **`cargo test --release` in `rust/`:**
  - 330 unit tests. Seven new ones, in `rust/src/consensus/tests/auto.rs`,
    port Java's `AutoTransferTest` cases with the same schedules and expected
    lines:
    - the most caught-up member is chosen, by its match index, not its next
      index;
    - members not heard from lately are skipped, at the window's boundary,
      and a refusal counts;
    - a member not heard from counts from the election, afresh in each
      leadership, after a crash too; replies of other terms do not count;
    - the window is the minimum election timeout, not the maximum (a whole
      cluster);
    - a learner is never chosen;
    - the refusals, where a named transfer would be refused;
    - the choice is made once and runs as a named transfer, with the chosen
      target as a refused client's hint.
  - In `rust/src/app/handover_tests.rs`, three cases replace the refusal of
    the new variants, from Java's `HandoverScenarioTest`:
    - with all followers equal, `auto` chooses the named target, and its
      trace equals the `transfer` run's but for the input, on seed 0 and on
      seeds 1 to 12 in four configurations;
    - a server down for two timeouts is not chosen: `down-target` aborts and
      `down-auto` completes, with fewer unavailable ticks, on seeds 1 to 8 in
      four configurations; the lossy seeds 38 and 17 ask a later leader;
    - a refused automatic transfer ends the wait (seed 76, 400 per mille).
  - The rendering test adds the `down-auto` summary line.
  - 59 parity tests. The two new ones are the fixtures. The refusal of
    `handover auto` is gone from the handover options test.
  - Not ported as unit tests: Java's property over faults in sixteen
    configurations, and the transfer metrics of plans (they come with the
    experiment runner). The sweep covers the variants with faults and options.
- **A mutation probe:** counting a member as heard from lately at exactly the
  minimum election timeout (`<=` for `<`) makes three of the new tests fail.
  With the code restored, they pass. A first attempt at the probe did not
  apply, because `cargo fmt` had split the line; the tests passing then
  proved nothing, and the probe was applied again on the right line.
- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported.
- **`cargo fmt --check`:** clean.
- **Differential runs against the Java jar:** see
  [Sweep results](#sweep-results).
- **`java tools/Chronos.java verify`:** not re-run for this commit. Nothing
  under `src/` or `tools/` changed since it last passed.

### Sweep results

`diff18.sh`, on a binary pinned after a clean `cargo build --release`,
against `build/chronos.jar` (Temurin 25.0.5.1): **745 lines compared, 2
mismatches**. Each line compares stdout, stderr, and the exit code. The lines
cover:

- the handover variants `auto`, `down-target`, `down-auto`, `transfer`, and
  `lost-target`, under no options, `prevote=on`, `checkquorum=on`, both,
  `leasevote=on`, `leasevote=on prevote=on`, and `snapshot=4`;
- seeds 0, 7, 42, and -5 with no faults, jitter 1 and loss 50, jitter 3 and
  loss 150, and jitter 10 and loss 500; `drift=` with faults; and
  `regions=abbaa far=8`;
- per variant, the seeds Java's tests single out (17, 38, 76, 116) at 200 and
  400 per mille, `lease=1100` with PreVote and `batchreads=on`, and
  `expiry=60`;
- `auto` on seeds 1 to 12 and `down-auto` with jitter 1 on the same seeds;
- the demo's refusals, and options of later milestones.

The two mismatches are intended: `handover auto anchor=on` and
`handover down-target disk=4`. Java runs them, and Rust refuses `anchor=on`
and `disk=4` (exit 2) until v1.23's and v1.27's milestones.

## Findings and limitations

- GitHub CI still cannot confirm this. Both jobs are refused before starting
  by the account's billing block (see the
  [R3 journal](2026-12-14-r3-rust-raft.md)).
- The finite differential runs are evidence, not proof of equivalence.
- The laboratory's Transfer (auto) control and the `transfer NODE auto`
  script line come with the laboratory.

## Student explain-back

Not assessed. The Rust port is not part of the defense material (ADR-0041).

## Next session

R19: message sizes and chunked snapshots (v1.23,
[ADR-0034](../05-decisions/0034-message-sizes-and-chunked-snapshots.md),
`wide=on`, `bandwidth=B`, `chunk=C`, `anchor=on`).
