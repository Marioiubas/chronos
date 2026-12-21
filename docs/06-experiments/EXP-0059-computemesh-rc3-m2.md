---
title: "EXP-0059 — Model revision 2 of ComputeMesh 1.3.0-rc.3: s1 at a coordinator restart (E6-2)"
type: experiment
status: verified
created: 2026-12-21
updated: 2026-12-21
tags: [chronos]
---

# EXP-0059 — Model revision 2 of ComputeMesh 1.3.0-rc.3: s1 at a coordinator restart (E6-2)

This note validates
[ADR-0054](../05-decisions/0054-computemesh-rc3-model-revision-2.md), the fix
for E6-2 of [EXP-0058](EXP-0058-computemesh-1.3-triage.md).

**Every result here is a simulated result**, or a comparison of simulated
results with the real observations E5 already recorded
([EXP-0057](EXP-0057-computemesh-1.3-campaign.md)). No ComputeMesh process ran
in this experiment, and nothing here is acceptance or operational evidence.

## Question

Does model revision 2 (`computemesh-1.3.0-rc.3+m2`) remove E6-2's
discrepancy, s1 `not_exercised` against the harness's `pass`, and change
nothing else? Can an `expect=exercised` contract keep it from coming back?

## Setup

- **Chronos:** source revision `8694d2c`, clean tree.
- **Rust:** 1.97.0, std only.
- **Host:** Linux 6.18.44 (this cloud container).
- **ComputeMesh:** the model source is `101532e` (1.3.0-rc.3), unchanged.
- **Observations:** the committed E5 files, harness `9b1ad88`, system
  `101532e`, read unchanged from `data/exp-0057/{local,ci,macos}/observations/`.
- **Data:** all of it is in `data/exp-0059/`.

Commands, from the repository root, with `B=rust/target/release/chronos` and
`D=docs/06-experiments/data/exp-0059`:

```sh
cargo test --release                       # in rust/: 668 + 82 parity, all pass
cargo clippy --release --all-targets       # no warnings
# the seven service scenarios under m2, from the unchanged rc.3 files (20 seeds each)
$B predict rust/differential/1.3.0-rc.3/NAME.json $D/predictions model=computemesh-1.3.0-rc.3+m2
diff data/exp-0056/predictions/NAME-prediction.json $D/predictions/NAME-prediction.json   # prediction-diff.txt
# each E5 observation set (macOS halves -a and -b separately, as in EXP-0057)
$B compare $D/predictions/NAME-prediction.json OBSERVED.json $D/differentials/SOURCE/NAME
# the contract, from an m2 copy of the scenario named e6-2-coordinator-restart-s1
$B scenario $D/contract-source/e6-2-coordinator-restart-s1.json $D/contract-source/bundle
$B contract $D/contract-source/bundle/e6-2-coordinator-restart-s1-scenario-evidence.json $D/contract \
    expect=exercised checks=s1-replicas-stay-up
$B contract-check $D/contract $D/contract-check at=2026-12-21T12:00:00Z
# the same contract from an m1 copy, in scratch (negative-control-m1.txt)
$B verify-evidence MANIFEST              # every manifest under $D
```

## Results

**The predictions.** `prediction-diff.txt` compares each m2 prediction with
its committed m1 prediction (EXP-0056):

- in all seven scenarios, the only change is the `model` line;
- in `replica-coordinator-restart`, s1 also changes, from `not_exercised` (0
  pass, 20 not exercised) to `holds` (20 pass, 0 not exercised).

That is exactly what ADR-0054 §3 expected. The traces are the same: the unit
tests check that an m1 and an m2 run of each scenario have one trace SHA-256.

**The comparisons.** The 26 comparisons are tallied in `summary.csv`, and every
changed row is in `verdict-changes.csv`. The comparisons cover 7 scenarios on
local and CI, and on macOS 2 scenarios plus 5 in two halves.

| | Rows changed from m1 | What changed |
|---|---|---|
| `replica-coordinator-restart`, local | 10 | s1, `discrepancy` → `agree` |
| `replica-coordinator-restart`, CI | 10 | s1, `discrepancy` → `agree` |
| `replica-coordinator-restart`, macOS (5 + 5) | 10 | s1, `discrepancy` → `agree` |
| Every other row of the seven scenarios | 0 | — |

- **`replica-coordinator-restart` now has no discrepancy** on any host.
  `compare` exits 0. What remains is s8 `reproduced` in every run, which is D-1
  as predicted (kind 5, for the owner).
- **macOS `service-stop` keeps its 9 discrepancies** and exits 1. These are
  E6-3, a harness timing error fixed in `892c6ef`. They come from the E5
  observations, not from m2.

**The contract.** It is in `data/exp-0059/contract/`:

- **Name:** `e6-2-coordinator-restart-s1`, saved with `expect=exercised` on s1.
- **The policy's SHA-256:** `bf32f445…9a85`.
- **`contract-check`:** 1 of 1 met (2 observations, 0 violations, verdict
  `pass`); the trace is the same as when the contract was saved; exit 0. The
  contract report is `pass` and adds the `exercised` limitation.
- **The negative control** (`negative-control-m1.txt`): the same scenario under
  m1 is refused, because s1 has 0 observations; exit 1.

The unit test `an_exercised_contract_guards_a_check_that_must_keep_running`
repeats the same pair.

**The evidence.** All 35 manifests under `data/exp-0059/` verify with
`verify-evidence`.

## Question 3: the harness's s1 (2026-12-21)

The owner asked for the harness's s1 to be tightened ("Tighten harness s1").

**Before.** The harness counted s1 as exercised whenever it had a sample, so a
run in which no replica ever stopped still passed s1.

**After** (ComputeMesh draft pull request Marioiubas/computemesh#17, harness
`d54a11d`): s1 is exercised only with at least one of:

- a replica process that ended during the run;
- a replica placed again, meaning a second run of one index;
- a coordinator restart.

Its rules are unchanged. Its note now says which of these happened. This
matches the model, which counts an exit, a loss, an abort at the stop, and,
under m2, a restart.

**The first try counted ended processes and restarts only.** That ran on an
uncommitted tree over `4dee6b2`; the observations name it `+uncommitted`. In it,
`replica-worker-kill` became `not_exercised`, although its replica was lost and
placed again. The killed worker's replica outlives it as an orphan (h4), so no
replica process ended. Counting a replica placed again closes that gap. This
first try is kept as evidence of why that rule exists.

**Runs:** one run per scenario, in this container (Linux 6.18.44) and in CI,
GitHub Actions run 50853802339. CI's 22 checks all pass on `d54a11d`. Each
observation was compared with its m2 prediction. The data is in
`data/exp-0059/harness-s1/`, and the table is `summary.csv`.

| Set | s1 exercised | s1 verdict against m2 | `compare` |
|---|---|---|---|
| First try (uncommitted) | 6 of 7; worker-kill `not_exercised` | 6 `agree`, 1 `not_exercised` | 7 × exit 0 |
| Local, `d54a11d` | 7 of 7 | 7 `agree` | 7 × exit 0 |
| CI, `d54a11d` | 7 of 7 | 7 `agree` | 7 × exit 0 |

What exercised s1, at `d54a11d`, the same locally and in CI:

| Scenario | Replica runs ended | Placed again | Coordinator restarts |
|---|---|---|---|
| `replica-worker-kill` | 0 | 1 | 0 |
| `service-stop` | 2 | 0 | 0 |
| `replica-coordinator-restart` | 2 | 2 | 1 |

In every other scenario, replica runs ended and were placed again.

**What was kept, and what was not:**

- **The CI bundles** were downloaded through the REST API, and every
  `SHA256SUMS` line verified. Only their observations, `environment.json` and
  `SHA256SUMS` are kept; the artifacts expire on 2027-01-20.
- **The coordinator and worker logs are not committed,** because they print
  tokens.
- **All 21 comparison bundles verify.**

No `not_exercised` was seen at `d54a11d`. A run where no replica stops would
show it, but none of the seven scenarios has such a run.

## Limitations

- **No new real runs.** The comparison reuses E5's observations, which are 30
  coordinator-restart runs in all.
- **The harness's s1 criterion was tightened later** (see question 3 above).
  That change has one run per scenario per host.
- **A replica waiting out a backoff when the coordinator dies is not
  judged.** It is not live, so m2 adds no restart deadline for it. It is still
  restored `Pending`, and its status is judged.
- **Twenty seeds per scenario** are evidence, not proof.
- **The contract's rule is not in CodeProof.** It is written for CodeProof's
  pipeline, but nothing here submits it, and no one has reviewed it
  independently.

## Conclusion

Under `computemesh-1.3.0-rc.3+m2`, E6-2 is gone:

- s1 is judged at a coordinator restart and holds;
- the 30 E5 rows that disagreed now agree;
- no other verdict in the seven service scenarios moved.

`computemesh-1.3.0-rc.3` and its committed outputs are unchanged. The
`exercised` contract fails if s1 stops being judged there.

## Relationships

- Validates [ADR-0054](../05-decisions/0054-computemesh-rc3-model-revision-2.md).
- Re-compares [EXP-0057](EXP-0057-computemesh-1.3-campaign.md)'s observations
  against new predictions; the old predictions are in
  [EXP-0056](EXP-0056-computemesh-1.3-services-model.md).
- Closes E6-2 of [EXP-0058](EXP-0058-computemesh-1.3-triage.md).
