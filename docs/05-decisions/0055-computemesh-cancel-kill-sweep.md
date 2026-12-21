---
title: "ADR-0055 — A declared fault-timing sweep for the cancel/kill race (E6-1)"
type: adr
status: accepted
created: 2026-12-21
updated: 2026-12-21
tags: [chronos]
---

# ADR-0055 — A declared fault-timing sweep for the cancel/kill race (E6-1)

**Status: accepted** on 2026-12-21. The owner said "Build ADR-0055", and that is
taken as accepting the draft as written, with all three questions answered:

- question 1: a reviewed `chronos-sweep/1` file;
- question 2: one tick either way, with only the named fault moved;
- question 3: the guard scenario on draft PR #17.

Built and validated; see [As built](#as-built-2026-12-21) and
[EXP-0060](../06-experiments/EXP-0060-computemesh-cancel-kill-sweep.md).

Accepting it authorized:

- the Chronos changes below, on the development branch;
- one harness scenario and its CI matrix entry on ComputeMesh draft PR #17.

It authorized nothing in ComputeMesh `src/`, CodeProof, IntelligenceOS or any
acceptance pin.

## Context

### What E6 found

[EXP-0058](../06-experiments/EXP-0058-computemesh-1.3-triage.md) triaged E6-1 as
[ADR-0052](0052-computemesh-real-system-differential.md) §7's kind 3, an
under-specified prediction:

- **Where.** `cancel-then-worker-kill`
  (`rust/differential/1.3.0-rc.3/cancel-then-worker-kill.json`, SHA-256
  `d5e4b907…49a1`). Six long tasks run on two workers with two slots each. Job 1
  is cancelled at tick 60, and worker `n3`'s process is killed at tick 61 and
  restarted at tick 80.
- **The prediction.** The kill lands before the abort, in 20 of 20 seeds:
  - `h4-no-orphans` fails;
  - `orphaned_runs` is 2.
- **The real system.** Every real run had 4 live task processes before the
  cancel and 0 before the kill, one tick (250 ms) later. So h4 passed and
  `orphaned_runs` was 0, in 30 of 30 runs: 10 local, 10 CI and 10 macOS
  ([EXP-0057](../06-experiments/EXP-0057-computemesh-1.3-campaign.md)).
- **What agreed.** i7 (no requeue after a cancel), the outcome `1:CCCCCC`, and
  every other property agreed in every run.
- **The 60 discrepancy rows:** h4 and `orphaned_runs` in each of the 30 runs,
  which is 20 rows per host (EXP-0057 §"The 30 discrepancy rows (per host), for
  E6", item 1).
- **Pre-registered.** [ADR-0053](0053-computemesh-1.3-differential-campaign.md)
  §4.1 wrote down this race, and its triage as kind 3, before any real run.

### Why the prediction is under-specified

The model moves every message in hops of at least one tick (250 ms):

- the cancel reaches the coordinator in one hop;
- the abort reaches `n3` in a second hop.

In the real system both hops are local TCP over loopback, which takes
milliseconds. So the real abort ends the task processes inside the tick in which
the model is still carrying it. This is a limit of the model's time resolution.
Two events less than a tick apart have no order the model can resolve.

The scenario put the kill exactly one tick after the cancel, which is inside that
limit. A prediction that names one order for them claims more than the model
knows.

### What was checked (2026-12-21, scratch, not committed)

The same scenario was predicted again with the kill moved alone, and the restart
left at tick 80. Each row is 20 seeds under model `computemesh-1.3.0-rc.3`, the
model the E5 predictions were made with (m2 changes only s1, ADR-0054):

| Kill at | h4 | `orphaned_runs` | i7 | Outcome |
|---|---|---|---|---|
| 61 (the scenario) | fails 20 of 20 | 2 to 2 | holds 20 of 20 | `1:CCCCCC` 20 of 20 |
| 62 | holds 20 of 20 | 0 to 0 | holds 20 of 20 | `1:CCCCCC` 20 of 20 |
| 63, 64, 70 | holds 20 of 20 | 0 | holds 20 of 20 | `1:CCCCCC` 20 of 20 |

One tick decides the race. Nothing else in these rows changed with it.

### Why the existing sweep cannot cover it

- **ADR-0052 D1 as built** varies the seed only. With the scenario's `jitter` of 0
  and `loss` of 0, all 20 seeds give the same timing.
- **Sweeping jitter does not help.** In the model, jitter only ever adds delay to
  a hop (`seeded_delay` in `rust/src/network/simulated.rs` draws 0 to `jitter`
  extra ticks). A later abort cannot reach the real order, in which the abort
  comes first.
- **ADR-0052's own design text** (§"Building a prediction") said a sweep covers
  "seeds, jitter, and the timing perturbations listed in the scenario". The third
  of these was never built. This ADR builds it, and only for this case.

### The rule this ADR must keep

ADR-0052 §7, kind 3: "The sweep is widened, and the widening is recorded with its
reason. A prediction is never widened just to absorb a discrepancy that has
another explanation."

Another explanation would be:

- a harness error (kind 2): for example the harness counting processes too late,
  or killing the wrong worker;
- a real defect (kind 4).

Neither fits:

- The harness samples every 250 ms, and it saw 4 live task processes before the
  cancel in every run, so it does see them.
- The kill named `n3`'s process in every run.
- A real abort that ends task processes promptly is the documented behaviour, not
  a defect.

The remaining risk is that a widened h4 could no longer catch a real abort that
fails. That is addressed by D3.

## Decision

### D1. A sweep file, reviewed like a scenario

A new small format, `chronos-sweep/1`, declares one widening. The file for E6-1
would be `rust/differential/1.3.0-rc.3/sweeps/cancel-then-worker-kill.json`:

```json
{
  "schema": "chronos-sweep/1",
  "scenario": "cancel-then-worker-kill.json",
  "scenario_sha256": "d5e4b9073f842a6de28670b983fe947429eda33d60d957a889f77407fcc849a1",
  "perturbations": [
    {"fault": {"at": 61, "kind": "crash", "node": "n3"}, "offsets": [0, 1]}
  ],
  "decision": "ADR-0055",
  "reason": "The model's hops are at least one tick; real loopback hops are milliseconds. A kill one tick after a cancel is inside the model's time resolution, so its order against the abort is not determined (E6-1, EXP-0058)."
}
```

Each kind of file has its own job:

- **The scenario file is not changed.** Its SHA-256 stays the one that the harness
  on Marioiubas/computemesh#17 pins, so the existing real observations compare
  without new runs.
- **The sweep file names the scenario by SHA-256.** `predict` refuses a scenario
  with a different digest.
- **The sweep file is a reviewed, committed file**, not a command-line flag.
  Widening a prediction therefore always leaves a file in the diff, with its
  reason and its decision record.

### D2. `predict ... sweep=FILE`

- **It runs** each seed at each offset: for E6-1, seeds 1 to 20, each with the
  kill at 61 and at 62, so 40 model runs.
- **It refuses:**
  - a scenario whose digest is not the sweep's;
  - a fault that is not in the scenario exactly as written;
  - an offset that moves a fault before tick 0, past the horizon, or across
    another fault on the same node (here, past the recovery at 80);
  - more than one tick either way (`|offset| ≤ 1`). A wider sweep needs its own
    ADR.
- **The prediction records the sweep:**
  - `"varied": "seed,fault-offset"`;
  - the sweep file's SHA-256;
  - its `decision`;
  - its `reason`.

  The evidence file keeps each property's counts per offset, so the widening can
  be seen and is not folded away.
- **The result, from the check above:**
  - h4 is `varies` (20 pass, 20 fail);
  - `orphaned_runs` ranges from 0 to 2;
  - i7 holds in 40 of 40;
  - the outcome is `1:CCCCCC` in 40 of 40.

  This is to be confirmed when the change is built.
- **`compare` is not changed.** A `varies` property agrees with either real
  verdict, as ADR-0052 D1 already defines.
- **Committed predictions are not changed.** The new prediction is written next to
  them under a distinct name ending in `-swept`. The m1 and m2 predictions stay
  byte for byte.
- **The model is not changed.** The sweep takes `model=` as before (ADR-0054). The
  E6-1 prediction is built under `computemesh-1.3.0-rc.3+m2`, whose behaviour
  outside s1 is m1's.

### D3. A guard that keeps h4 strict

Once h4 is widened, this scenario alone no longer fails if a real abort stops
ending task processes. The proposal adds one new scenario,
`cancel-then-late-worker-kill`:

- it is the same scenario, with the kill at tick 70;
- that is 10 ticks (2.5 s) after the cancel, well outside the model's resolution;
- it has no sweep.

There the model predicts that h4 holds in 20 of 20 and that `orphaned_runs` is 0
(the 70 row above). A real run that leaves an orphan would be a discrepancy and
go to triage.

This needs a harness entry on the ComputeMesh draft PR #17: one `Scenario`
constant and one test, with no change to ComputeMesh `src/`. So it is asked for
separately (question 3).

### D4. Re-judging E5's observations

With the swept prediction, the 30 E5 observations of `cancel-then-worker-kill`
(local, CI and macOS) are compared again, unchanged:

- The expected result is that the 60 h4 and `orphaned_runs` rows become
  `agree`, and nothing else changes.
- Any other change is a finding, not something to fold in.
- The earlier differentials stay committed as they are.
- A short experiment record (EXP-0060) holds:
  - the new prediction;
  - the prediction diff;
  - the re-comparisons;
  - and, if D3 is accepted, the guard's local and CI runs.

## Consequences

- **E6-1 would be closed as kind 3**, with the widening in a file that names its
  reason. It is not a model change and not a ComputeMesh change.
- **The prediction format gains three optional fields** (the sweep digest,
  decision and reason) and a second `varied` value.
  - `chronos-prediction/1` is not among the formats pinned in
    `IntelligenceOS/contracts/` (only `simulation-evidence` is), so no contract
    change is proposed there.
  - Readers that ignore unknown fields are unaffected.
- **h4 on this scenario stops being a test of the abort's speed.** D3 moves that
  test to a scenario where the model can resolve it.
- **No acceptance pin, candidate ref, release branch, CodeProof record or Alpha
  001 pin changes.** The prediction stays a simulated result, and it is not
  operational evidence.
- **Java is untouched.** The ComputeMesh model and `predict` exist only in Rust,
  so Java/Rust parity and the historical fixtures are unaffected.

## Alternatives considered

1. **Sweep jitter.** Rejected: jitter only delays, so it cannot produce the real
   order (see Context).
2. **Change the model's hop latency, or the tick length** (a model revision, kind
   1). Rejected for now:
   - every scenario's timing would change, and every prediction would need a new
     baseline;
   - nothing else in E5 points to the hop latency;
   - the tick of 250 ms is the unit ComputeMesh's constants are read in (ADR-0047).

   If more races of this kind appear, a finer-grained model is the better answer.
   It would need its own ADR.
3. **Move the scenario's kill to tick 70 and drop the race.** Rejected: it
   changes the scenario that the 30 real runs observed, and it hides the race
   instead of recording it. D3 adds the later kill as a second scenario instead.
4. **A `sweep` key inside the scenario file.** Rejected: the scenario's SHA-256
   would change, the harness pin on #17 would move, and the E5 observations could
   no longer be compared without new runs.
5. **A `predict` command-line flag with no file.** Rejected: a widening would
   leave no reviewed record in the diff.

## Questions for the owner

1. **The mechanism.** Is a reviewed `chronos-sweep/1` file, named by the
   scenario's digest, the right place for a widening (D1 and D2)?
2. **The bound.** Is one tick either way (`|offset| ≤ 1`) the right limit, with
   only the kill moved?
3. **The guard.** May the harness on draft PR #17 gain
   `cancel-then-late-worker-kill` (D3)? That is a test file only, with
   ComputeMesh `src/` staying at `101532e`, plus one local run and one CI run.

## As built (2026-12-21)

### Chronos, `395645d`

- **`rust/src/computemesh/sweep.rs`** reads `chronos-sweep/1`. On its own, a
  file is refused for:
  - an unknown key or another schema;
  - a scenario given with a directory;
  - a SHA-256 that is not 64 lower-case hex digits;
  - a `decision` that is not `ADR-NNNN`, or an empty `reason`;
  - anything but exactly one perturbation;
  - an offset beyond one tick, an offset listed twice, offsets without 0, or
    only the offset 0.

  Against its scenario, `apply` also refuses:
  - another file name or SHA-256;
  - a fault that is not in the scenario exactly once, as written (keys compared
    in any order);
  - an offset that moves the fault outside 1 to the horizon, or onto or past
    another fault with the same target (a node, or a replica).
- **`Fault::with_at` and `Fault::target`** were added to
  `rust/src/computemesh/scenario.rs`.
- **`chronos-prediction/1` gained an optional swept record**
  (`rust/src/differential/mod.rs`). `sweep.varied` is `seed` or
  `seed,fault-offset`. The swept form adds:
  - `sweep_file` (name and SHA-256), `decision`, `reason`, `fault` and
    `offsets`;
  - `by_offset`, each offset's runs, outcomes, property counts and measurement
    ranges.

  Reading it back checks that the offsets add up to the totals, property by
  property. A sweep of seeds alone is written exactly as before.
- **One limitation line changes in a swept prediction.** "The sweep varies the
  seed only" is replaced by a line naming the sweep file.
- **`predict ... sweep=FILE`** (`predict_with` in
  `rust/src/app/differential_run.rs`). The bundle identity adds the sweep file's
  text and digest. The printed summary gives each offset's properties that differ
  between offsets.
- **Files:**
  - `rust/differential/1.3.0-rc.3/sweeps/cancel-then-worker-kill.json` (SHA-256
    `14cd2af3…08d8`);
  - the guard `rust/differential/1.3.0-rc.3/cancel-then-late-worker-kill.json`
    (SHA-256 `b64e6e93…d98c`).
- **Tests:** two new tests in `rust/src/app/differential_run_tests.rs`.

### ComputeMesh draft PR #17

- **`9be5d75`:** the guard scenario `cancel_then_late_worker_kill`, with a README
  row and the CI matrix entry. Test files only.
- **`b5794ea`:** `tests/windows.rs`, ported from `rc/1.3` (`317c510`,
  `0ed3df1`). On `9be5d75`, `windows-build` failed in a ComputeMesh test that
  was already failing at the pin itself.
  - The port did not make that test pass: on `b5794ea` a health-check
    grandchild still survived the check.
  - The test is intermittent across commits whatever the harness change, so it
    is not this ADR's change.
  - It is reported on PR #17 and left for the owner. Fixing it may need
    ComputeMesh `src/`, which stays at the pin.
  - One re-run on `b5794ea` passed, which leaves the head green (23 of 23).
- **`src/` is unchanged** at `101532e`.

### Results ([EXP-0060](../06-experiments/EXP-0060-computemesh-cancel-kill-sweep.md))

- **The swept prediction, as the draft expected:**
  - h4 `varies` (20 pass, 20 fail): offset 0 fails in 20 of 20, and +1 passes
    in 20 of 20;
  - `orphaned_runs` from 0 to 2;
  - i7 holds in 40 of 40;
  - the outcome is `1:CCCCCC` in 40 of 40;
  - every other property is the same at both offsets.
- **D4:** the 30 E5 observations compare again with 0 discrepancies. Exactly 60
  verdicts change, h4 and `orphaned_runs` from `discrepancy` to `agree`, 10
  runs each on local, CI and macOS. Nothing else changes.
- **The guard (D3)** agrees in 10 of 10 local runs and 10 of 10 CI runs (run
  50861313839): h4 passes, no run is orphaned, and i7 holds. Every run had 4
  live task processes before the cancel and 0 before the kill.
- **10 new CI runs of the race itself** (same campaign, harness `9be5d75`) also
  agree with the swept prediction.

## Links

- [ADR-0052](0052-computemesh-real-system-differential.md) §7 (the kinds) and D1
  (the sweep as built)
- [ADR-0053](0053-computemesh-1.3-differential-campaign.md) §4.1 (the race,
  pre-registered)
- [ADR-0054](0054-computemesh-rc3-model-revision-2.md) (m2, `predict model=`)
- [EXP-0057](../06-experiments/EXP-0057-computemesh-1.3-campaign.md) and
  [EXP-0058](../06-experiments/EXP-0058-computemesh-1.3-triage.md)
