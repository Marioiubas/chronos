---
title: "EXP-0055 — The exit-code property and the not_modelled verdict (ADR-0053 E3)"
type: experiment
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# EXP-0055 — The exit-code property and the not_modelled verdict (ADR-0053 E3)

Milestone E3 of
[ADR-0053](../05-decisions/0053-computemesh-1.3-differential-campaign.md). The
comparison gains two things that the real system shows and the old formats could
not carry:

- the exit status of `cmesh wait` on a job, as an `exit-code` property;
- properties that only the harness checks, such as s7, with the verdict
  `not_modelled`.

## Kind of evidence

- **Code and hand-written fixtures only.** No ComputeMesh process ran for E3.
- The `/2` fixture is labelled `fixture (hand-written, no real run)` and says
  nothing about ComputeMesh.
- The byte-identity check below re-runs `compare` on committed real
  observations. It shows that old outputs are unchanged, not anything new about
  ComputeMesh.

## What was built

The code is in `rust/src/differential/mod.rs` and `rust/src/app/differential_run.rs`.

- **`chronos-observation/2`.** It is `/1` with two required keys per run:
  - `exit_codes`: an object from a job number to the exit status of `cmesh wait`,
    0 to 255, or `null` when the harness could not see it.
  - `harness_only`: an object from a property id to `documented` (where the
    documentation states the behaviour, and what it states) and `observed` (one
    of `pass`, `fail`, `not_observable`, `not_exercised`).
  - A `/1` file that carries either key is refused as before ("Unknown key").
- **The predicted exit code is derived, not stored.** Prediction files do not
  change. For each predicted outcome, a job's letters give:
  - 0 when every task succeeded;
  - 2 when every task finished and one failed or was cancelled;
  - none ("unfinished") while a task is pending or running.

  1, an error, is never predicted. This is ADR-0053 §2's reading of `cmesh wait`.
- **Verdicts for `exit-code`:**
  - `agree` when the observed code is one the outcomes give;
  - `discrepancy` otherwise;
  - `not_observable` for `null`.
- **Verdicts for a harness-only property:** always `not_modelled`, with the
  predicted column `not modelled; documented: …`. It is never `agree`, and never a
  discrepancy.
  - A failure is counted apart as `harness_only_failures`, and `compare` prints
    one line for each.
  - Such a failure is a candidate documentation divergence (kind 5), for triage.
- **`chronos-differential/2`** is written when any observation compared is `/2`.
  - It lists six verdicts, with `not_modelled`, and `harness_only_failures`.
  - It adds two limitations to `/1`'s four.
  - Comparing `/1` files alone still writes `chronos-differential/1`.
- **Refusals:**
  - the exit code of a job that no predicted outcome has;
  - a harness-only id the model checks;
  - a harness-only id that is also a reported property;
  - a job key that is not a plain positive number.

## Commands and results

From `rust/`, with the toolchain at `/root/.cargo/bin`, Linux:

| Command | Result |
|---|---|
| `cargo test --release` | 641 passed, 1 ignored; parity 82 passed. Of these, 6 tests are new in `differential/tests.rs` (listed below). |
| `cargo clippy --release --all-targets` | 0 warnings |
| `cargo fmt --check` | clean |
| `chronos predict differential/worker-kill.json DIR`, then `chronos compare DIR/worker-kill-prediction.json differential/worker-kill-fixture-v2.json OUT` | exit 1. 54 verdicts over 3 runs: 5 agree, 1 reproduced, 1 discrepancy (run 2's exit code 1), 45 not_observable, 0 not_exercised, 2 not_modelled. Run 2's s7 is reported as failing against the documentation. Output in `data/exp-0055/fixture-v2/`. |
| The same with `worker-kill-fixture-agree.json` (`/1`) | exit 0, `chronos-differential/1`, the five `/1` verdicts only |
| `compare` again on every committed `*-differential.json` from EXP-0048 to EXP-0054, from the prediction and observation files whose SHA-256 each report records | 21 of 21 byte-identical: `data/exp-0055/v1-reports-unchanged.csv` |
| `java tools/Chronos.java check-docs` | PASS |

The new tests:

- `the_exit_code_follows_from_a_jobs_final_letters_as_cmesh_wait_reports_it`;
- `a_v2_observation_gives_exit_code_and_not_modelled_verdicts`;
- `a_comparison_of_v1_files_alone_stays_v1`;
- `a_v2_observation_is_read_strictly`: twelve mutations of the fixture, each
  refused;
- `compare_refuses_an_exit_code_or_harness_only_property_it_cannot_place`;
- `an_exit_code_the_outcomes_do_not_give_is_a_discrepancy`, the mutation check
  ADR-0053 asks for. The same observed code is compared with outcomes that give
  0, 2, none, and both 0 and 2. Only the outcomes that give 0 agree.

## Limitations

- No real observation is `/2` yet. The rc.3 harness (draft PR #17) still writes
  `/1`. Its volatile section already records `wait`'s exit code. Writing
  `exit_codes` and s7 there is harness work for E4 and E5, and its review is the
  maintainer's.
- The derivation reads one documented behaviour of `cmesh wait`, not ComputeMesh's
  code path. If `wait` changes, the derivation must be re-read with the pin.
- `not_modelled` compares with prose documentation. Its `documented` text is
  whatever the harness writes, and nothing checks it against the docs.
- All of this was written and tested by the agent. Independent verification is
  CodeProof's or a reviewer's.

## Next

E4: the services extension of `computemesh-1.3.0-rc.3`, covering s1–s6 and s8.
