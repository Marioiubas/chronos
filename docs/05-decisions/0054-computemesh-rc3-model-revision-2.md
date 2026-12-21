---
title: "ADR-0054 — Model revision 2 of ComputeMesh 1.3.0-rc.3: s1 at a coordinator restart (E6-2)"
type: adr
status: accepted
created: 2026-12-21
updated: 2026-12-21
tags: [chronos]
---

# ADR-0054 — Model revision 2 of ComputeMesh 1.3.0-rc.3: s1 at a coordinator restart (E6-2)

**Status: accepted** on 2026-12-21. The owner said "Build ADR-0054", and that
is taken as accepting the draft as written:

- question 1: the name `+m2`;
- question 2: the `exercised` mode inside `chronos-contract/1`.

Question 3 was answered later by "Tighten harness s1" (harness `d54a11d`). Built and validated; see
[As built](#as-built-2026-12-21) and
[EXP-0059](../06-experiments/EXP-0059-computemesh-rc3-m2.md).

Accepting it authorized:

- the Chronos changes below, on the development branch;
- one new `contract` mode.

It authorized nothing in ComputeMesh, CodeProof, IntelligenceOS or any
acceptance pin.

## Context

### What E6 found

[EXP-0058](../06-experiments/EXP-0058-computemesh-1.3-triage.md) triaged E6-2 as
[ADR-0052](0052-computemesh-real-system-differential.md) §7's kind 1, a model
error:

- **Where:** `replica-coordinator-restart`, in all 10 real runs on each platform
  ([EXP-0057](../06-experiments/EXP-0057-computemesh-1.3-campaign.md)).
- **The prediction:** s1 (`s1-replicas-stay-up`) is `not_exercised`, in 20 of 20
  seeds.
- **The harness:** s1 `pass`.
- **The real system:** it broke none of s1's rules. No replica was Succeeded or
  Failed, none was Cancelled before the stop, and none was pending too long.

The disagreement is about *when s1 counts as exercised*. It is not about whether
s1 held.

### Why the model said `not_exercised`

`rust/src/computemesh/service_check.rs` counts an s1 observation, and judges
s1's rules, only on:

- a replica's `Completed` note (it exited);
- a replica's `Lost` note (its worker was removed).

When the coordinator dies, its replicas end too: the worker kills them when its
session drops. The new coordinator then does two things:

- it restores the job, turning `Running` into `Pending` (`restore_job`, at
  `101532e`, in both ComputeMesh's `src/scheduler.rs` and the model);
- it places the replica again once a worker registers.

No `Completed` and no `Lost` note is written on that path. So s1's third
clause, "a lost replica is placed again while a worker has room", is never
judged after a restart, although its intent covers that case.

The checker already knows these replicas exist. At each `Epoch` after the first,
it counts the previous incarnation's live service leases as
`replicas_stopped_by_restarts`, for s8. It simply never hands them to s1.

### Rules this decision must keep

- §7, kind 1: a model error is fixed under a **new model version** and an ADR,
  and a Chronos `contract` is saved so the old behaviour cannot return
  unnoticed.
- [ADR-0053](0053-computemesh-1.3-differential-campaign.md) §1: committed
  outputs stay byte for byte. That covers `computemesh-1.3.0-rc.3`'s E4
  predictions in `docs/06-experiments/data/exp-0056/predictions/`.
- A prediction is never widened to absorb a discrepancy. The fix must change what
  the model *checks*, for a reason in ComputeMesh's code, not move a verdict.

## Decision

### 1. A new model name for the same target revision

- **The name:** `computemesh-1.3.0-rc.3+m2`, "model revision 2 of rc.3".
- **The source:** the same as `computemesh-1.3.0-rc.3`:
  `computemesh@101532e42e9cbb011858aa4f836abb805122bd1b (1.3.0-rc.3)`.
- **How `compare` treats it:** `compare` matches a prediction to an observation
  by the model source's revision, so m2 predictions compare with the E5
  observations as they are. The prediction file names the model, so an m1 and an
  m2 prediction can never be confused.
- **The suffix:** `+` is SemVer's build-metadata separator. The target is the
  same; only the reading of it changed. A later rc gets its own pin (ADR-0053
  §1), never an `+mN` suffix.
- **m1 stays.** `computemesh-1.3.0-rc.3` keeps running exactly as now, with its
  E6-2 error recorded. Its scenarios, predictions and reports do not change.
- **The code:** `Version` gains a third value, `V1_3_0Rc3M2`. The batch rules,
  the services model and the trace are shared. Only the service checker reads
  the version, so an m1 and an m2 run of one scenario and seed have the same
  trace SHA-256.

### 2. What s1 judges under m2

Under m2, s1 also covers each replica stopped by a coordinator restart.

**At an `Epoch` note after the first,** for each live lease of the previous
incarnation whose job is a service that is not cancelled:

- **One observation.** This is the same unit as a `Completed` or `Lost` note:
  one replica that ended and must run again.
- **A pending restart** for its `(job, slot)`, with the reason `restart`:
  - It is added to the new incarnation, after its state is reset.
  - It has no deadline yet. A replica can only be placed once a worker belongs
    to the new incarnation, and E5's restarts bring the workers back at
    different times.
  - It carries no restart backoff. ComputeMesh keeps backoff streaks in memory,
    and `restore_job` makes the slot `Pending` with nothing to wait for. The
    model's copy does the same. s2 stays limited to `exit` restarts.

**At the first `WorkerAdded` of the new incarnation that leaves a free slot,**
every pending restart without a deadline gets one: that tick plus
`HOUSEKEEPING`. This is the margin a `Lost` replica already gets. From then on,
the existing `overdue` rule applies unchanged: a restart still unplaced at its
deadline, while a worker has room, is an s1 violation.

**At each `RestoredJob` note of a service that is not cancelled,** the
existing `status_rule` judges every slot's restored status:

- `Pending` and `Running` are allowed;
- `Succeeded` and `Failed` are violations;
- `Cancelled` is a violation, because the service is not cancelled.

This catches a restore that ends a replica. These are not extra observations:
the `Epoch` already counted the replicas.

**s1's `observed_from` becomes** `["Completed", "Lost", "Epoch", "RestoredJob"]`
under m2. Its title does not change.

**Nothing else changes:**

- s2 to s8 are unchanged;
- no measurement is added or renamed, so m2's measurement set equals m1's;
- a pending restart that never gets a deadline is judged at the end exactly as
  now. With no worker ever back, there is nothing to place on, so it is not a
  violation.

### 3. Expected effect, to be checked when built

| Scenario | s1 under m1 | Expected s1 under m2 |
|---|---|---|
| `replica-coordinator-restart` | `not_exercised` (20 of 20) | holds, 20 pass |
| The other six service scenarios | as committed | unchanged |

The other six are `replica-crash`, `replica-crash-loop`,
`replica-stale-report`, `replica-unhealthy`, `replica-worker-kill` and
`service-stop`. None of them restarts the coordinator after the service starts.
The build must confirm this by diffing each m2 prediction against its m1
prediction:

- the only difference allowed is the model name, plus s1's counts and
  `observed_from` in `replica-coordinator-restart`;
- any other difference stops the work and is reported.

### 4. The contract: a new mode, `expect=exercised`

§7 asks for a contract, but [ADR-0048](0048-codeproof-acceptance-reports.md)'s
contracts cannot express this fix:

- `contract` refuses a check without violations;
- `expect=fixed` and `expect=detected` both start from a counterexample.

Here there is none. The old behaviour is not a violation; it is a check that
never runs.

**The new mode.** This ADR proposes a third mode, `expect=exercised`:

- **`contract`** saves one only for a check that has at least one observation
  and no violations in the bundle. Anything else is refused. As built, the
  refusal exits 1, like `contract`'s other refusals; see
  [As built](#as-built-2026-12-21).
- **`contract-check`** passes when the run's check has at least one observation
  and passes:
  - an invariant must pass;
  - a hypothesis must have no violations.

  It fails when the check is `not_exercised` or violated.
- **The CodeProof id** is `chronos.contract.<name>.<check-id>.exercised`. The
  mode is part of the id, so the policy's digest binds it, as for the other two
  modes.
- **The limitation, stated first in the contract report:** a pass means the
  check ran on this scenario and held. It does not mean the modeled system is
  correct.

**The schema stays `chronos-contract/1`.** The mode is a field value that
already exists. An older Chronos refuses an unknown mode rather than misreading
it.

**The contract itself:**

- **Name:** `e6-2-coordinator-restart-s1`.
- **Mode and check:** `expect=exercised`, `checks=s1-replicas-stay-up`.
- **What it is saved from:** an m2 `scenario` bundle of
  `replica-coordinator-restart`, seed 1.
- **Where it is stored:** `docs/06-experiments/data/` (the Chronos side).
- **What it guards:** if a later change to the checker stops judging s1 at a
  restart, `contract-check` fails.
- **Where its rule belongs:** with CodeProof, pinned by digest (ADR-0048).
  Chronos does not submit it there.

### 5. How the result is checked

- **Unit tests** in `service_tests.rs`:
  - a restart with a worker back and room: s1 exercised and passing;
  - a restart where the replica is never placed although a worker has room: an
    s1 violation at the deadline;
  - a restart with no worker back: exercised, with no placement violation;
  - a restored `Succeeded` slot: an s1 violation;
  - m1's checker on the same traces, unchanged.
- **Regression guards:**
  - every existing m1 test, fixture and committed prediction stays byte for
    byte;
  - `cargo test --release` and `java tools/Chronos.java verify` pass.
- **The comparison:** `predict` the seven service scenarios under m2. Then
  `compare` the committed E5 observations with them:
  - EXP-0057's local, CI and macOS observations, with no new real runs;
  - expected: s1 `agree` in all 30 coordinator-restart rows, and no other
    verdict changed.
- **Where it is recorded:** a new experiment note (EXP-0059) holds the m1 and m2
  diff, the comparisons and the contract check.

## As built (2026-12-21)

**Code, at Chronos `8694d2c`:**

- `Version::V1_3_0Rc3M2`, named `computemesh-1.3.0-rc.3+m2`, with
  `MODEL_RC3_SOURCE`. Services are taken by both rc.3 readings.
- `service_check::check` takes the version. Under m2:
  - an `Epoch` after the first turns each live lease of a service that is not
    cancelled into one s1 observation and a restart with no deadline;
  - a `WorkerAdded` that leaves a free slot gives those restarts the deadline
    `t + HOUSEKEEPING`;
  - `RestoredJob` statuses go through `status_rule`.
- `contract` and `contract-check` take `expect=exercised`; `checks=` is
  required.

**Two corrections to the draft:**

1. **`compare` checks the scenario file's SHA-256, not only the revision.** So
   §1's claim that m2 predictions "compare with the E5 observations as they
   are" was true only if the scenario file is unchanged. An m2 copy of a file
   (with `model` changed) has another digest, and `compare` refuses it.
   - **Built instead:** `predict FILE DIR model=NAME` reads an rc.3 file under
     m2 and keeps the file, and its SHA-256, in the prediction.
   - **The rule for `NAME`:** it must be a model with the same source as the
     file's model. `computemesh-1.2.1` and unknown names are refused.
   - **The record:** the bundle's identity records the `model`.
2. **The refusal exits 1, not 2.** `contract` reports every refusal as an
   error, exit 1. Only `contract-check` distinguishes "refused" (exit 2) from
   "not met" (exit 1). The draft's "exit 2" was wrong; the behaviour follows the
   existing command.

**The contract.** It is named `e6-2-coordinator-restart-s1`: an m2 copy of the
scenario renamed to that name. It is saved in
`docs/06-experiments/data/exp-0059/contract/`.

**Validation results**, all simulated
([EXP-0059](../06-experiments/EXP-0059-computemesh-rc3-m2.md)):

- **The predictions.** m2 differs from m1 only in the `model` line, and in
  `replica-coordinator-restart`'s s1, which goes from `not_exercised` to holds
  in 20 of 20 runs.
- **The comparisons.** Re-comparing E5's local, CI and macOS observations
  changes exactly 30 rows: s1 `discrepancy` → `agree` on coordinator-restart.
  Nothing else changes.
- **The contract.** It is met (2 observations, 0 violations). The same
  scenario under m1 is refused (0 observations).
- **The tests.** `cargo test --release` passes (668 + 82 parity), and clippy is
  clean.

## Alternatives

**Edit `computemesh-1.3.0-rc.3` in place.** This is the smallest change, but it:

- breaks §7's "new model version";
- breaks ADR-0053 §1's byte-for-byte rule for committed predictions;
- erases the evidence that EXP-0057's mismatch was real.

Rejected.

**Count s1 as exercised whenever a service runs,** as the harness does (it
counts any sample). This would make s1 exercised in every service scenario,
including ones where nothing ever stopped. That widens the claim to absorb the
discrepancy, which §7 forbids, and it judges no rule the model did not already
judge. Rejected. Whether the harness's criterion should become stricter is left
as a question for the owner.

**Give restart dues a deadline at the restart itself (`t + HOUSEKEEPING`).**
With no worker registered yet, the free count is 0, so `overdue` would drop
every such due without judging it. The rule would look exercised but never
check placement. Rejected in favour of starting the deadline at the first
`WorkerAdded` with room.

**Add a measurement for replicas placed after a restart.** This is useful, but
it changes m2's measurement set and is not needed for the fix. Deferred.

**Guard the fix with a test only, and no contract.** It is cheaper, but §7 asks
for a contract, and a contract is what CodeProof can pin by digest. Kept as the
fallback if the owner rejects the new mode. In that case §4 is dropped, and
EXP-0059 records that §7's contract step was not met.

## Consequences

**Benefits**

- s1 judges the restart path in ComputeMesh's own restore code. E6-2's
  mismatch should become `agree`, without changing what s1 claims elsewhere.
- m1's history and committed data stay as evidence.
- `expect=exercised` can guard any later fix whose old fault was a check that
  never ran.

**Costs**

- **Two model names for one revision.** Every rc.3 prediction must say which
  one it uses. The campaign's later work should use m2.
- **The checker takes the version** as a parameter. That touches `scenario.rs`
  and the service tests.
- **The new mode is visible to CodeProof.** It adds an id suffix CodeProof's
  rules must accept as a plain string, and it widens `chronos-contract/1`'s set
  of modes. Both need the owner's acceptance.

**Limitations**

- This is still a reading of the source. An m2 `pass` on 20 seeds is evidence,
  not proof.
- The harness side was tightened afterwards, under question 3 (harness
  `d54a11d`).
- Nothing here is ComputeMesh acceptance evidence, operational evidence, or a
  CodeProof decision.

**Reversal.** Drop `V1_3_0Rc3M2` and the `exercised` mode. m1 is untouched
throughout.

## Validation

§5's checks were run; the results are in
[EXP-0059](../06-experiments/EXP-0059-computemesh-rc3-m2.md) and summarised in
[As built](#as-built-2026-12-21).

## Questions for the owner

Questions 1 and 2 were answered by "Build ADR-0054" (the draft as written).
Question 3 was answered "Tighten harness s1". The change is harness `d54a11d`
on Marioiubas/computemesh#17. s1 is now exercised only by one of:

- a replica process that ended;
- a replica placed again;
- a coordinator restart.

All seven service scenarios agree with m2, locally and in CI
([EXP-0059](../06-experiments/EXP-0059-computemesh-rc3-m2.md#question-3-the-harnesss-s1-2026-12-21)).

1. **The name.** Is `computemesh-1.3.0-rc.3+m2` acceptable for a model revision
   of an unchanged target? An alternative is `computemesh-1.3.0-rc.3-model2`.
2. **The contract mode.** May `chronos-contract/1` gain the `exercised` mode, or
   should a mode change be a new schema version (`chronos-contract/2`)?
3. **The harness's criterion.** Should the harness's s1 also count as exercised
   only when a replica stops? That would be a harness change on the draft pull
   request, Marioiubas/computemesh#17, with the same review as other harness
   changes.

## Relationships

- Fixes E6-2 of [EXP-0058](../06-experiments/EXP-0058-computemesh-1.3-triage.md),
  under [ADR-0052](0052-computemesh-real-system-differential.md) §7, kind 1.
- Extends [ADR-0053](0053-computemesh-1.3-differential-campaign.md) §1, the rc.3
  pin and its model, and E4, the services checker.
- Extends [ADR-0048](0048-codeproof-acceptance-reports.md)'s regression
  contracts with one mode.
- Supersedes nothing. `computemesh-1.3.0-rc.3` (m1) stays accepted and
  unchanged.
