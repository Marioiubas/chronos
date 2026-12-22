---
title: "ADR-0059 — Extending the ComputeMesh 1.3 differential campaign to rc.9"
type: adr
status: accepted
created: 2026-12-21
updated: 2026-12-22
tags: [chronos]
---

# ADR-0059 — Extending the ComputeMesh 1.3 differential campaign to rc.9

**Status: accepted** on 2026-12-21 ("Accept ADR-0059"), with the four questions
answered as drafted:

1. Integrate the earlier sessions' rc.4–rc.7 stack.
2. Renumber their ADR-0054 and ADR-0055 to ADR-0060 and ADR-0061.
3. ADR-0057 §3's reading of k.
4. The Windows diagnostic draft PR and its runner jobs.

**Progress.**

- **G1 is done**
  ([EXP-0062](../06-experiments/EXP-0062-computemesh-rc4-rc7-independent-check.md)).
  All 57 recorded rc.4–rc.7 predictions and differentials are reproduced byte
  for byte. The exception is a provenance header in the rc.4 and rc.5 CSVs.
- **G2 is changed by the owner's choice** (2026-12-22, "Branch from other line").
  The two lines each built their own services model, so a merge could not keep both
  sides' predictions (EXP-0062, "What this found for G2"). Nothing is merged. The
  rc.9 work is on a new branch, `claude/computemesh-1.3.0-rc.9-campaign`, from the
  other line's head `0192178`, and this branch stays the rc.3 record. One later ADR
  would unify the two models. The renumbering (to 0060 and 0061) and G3 wait for it.
  It is accepted as [ADR-0063](0063-one-computemesh-services-model.md).
- **The rc.9 model is built** there, with its own ADR-0062 (`f49c0d6`): §3's pin, §4's
  check `s3c-restart-bound`, and §5's three scenarios. All 64 earlier predictions of
  that line are byte-identical.
- **The campaign is done on Linux and macOS** (EXP-0063 on that branch): ComputeMesh draft PR
  Marioiubas/computemesh#32, 19 scenarios, ten real runs each on each host, against
  the frozen package. The two hosts gave identical results; the counts are per host.
  - 190 of 190 runs completed, and `s3c` passed in all 120 service runs.
  - Verdicts: 1,810 agree, 30 reproduced (h4, documented), 20 discrepancies. All 20
    are the known kind 2 harness error of `cancel-then-worker-kill`.
  - No real defect was found.
- **#17's description (§8) is updated.**
- **The §7 Windows diagnostic ran**: draft PR Marioiubas/computemesh#30, 13
  Windows jobs ([EXP-0061](../06-experiments/EXP-0061-computemesh-rc9-reconciliation-and-windows.md)).
  It gave 390 trials, all clean. The one failure it caught was a stale file
  with no live writer. The concern stays open.

## Context

- **rc.9's behaviour is rc.7's.** ComputeMesh `rc/1.3` is at `e4a7c96`
  (1.3.0-rc.9). From rc.7 (`aceac04`) to rc.9, `src/` changes only in doc
  comments. rc.8 and rc.9 change the documented restart contract
  ([EXP-0061](../06-experiments/EXP-0061-computemesh-rc9-reconciliation-and-windows.md),
  Part 1).
- **D-1 and D-2 are resolved by reading.** Against rc.9's code and docs, both
  rc.3 divergences are resolved, also EXP-0061 Part 1. What remains is a new
  documented upper bound:
  - `starts − 1 ≤ restarts ≤ starts + k` per replica;
  - with `≤ starts − 1 + k` while the latest start runs, or if the service was
    stopped while it ran;
  - summed over replicas.
- **Other sessions already modelled rc.4 to rc.7.** That work was not done in
  this session; the table below is as those sessions report it:

  | Model | ADR (their numbering) | Branch | Head |
  |---|---|---|---|
  | `computemesh-1.3.0-rc.4` (and the rc.4 campaign) | 0054 | `proposed/computemesh-1.3.0-rc.4-differential` | — |
  | `computemesh-1.3.0-rc.5` (held dispatch, `s3b-restart-bound`) | 0055 | `proposed/computemesh-1.3.0-rc.5-differential`, Chronos draft PR #4 | — |
  | `computemesh-1.3.0-rc.6` (CM13-05) | 0056 | the same | — |
  | `computemesh-1.3.0-rc.7` (CM13-06, `started=false`, `start_fails_until`) | 0057 | the same | `0192178` |

  - **Their real runs.** They report 39 to 44 real macOS runs per candidate.
    Their harness branches are `claude/differential-harness-1.3.0-rc.4`
    through `-rc.7` in ComputeMesh.
  - **What this session checked.** Only that the branch's `cargo test
    --release` passes at `0192178` (655 + 82, EXP-0061). Their predictions and
    comparisons are *reported by previous agents*.
- **Document numbers collide.**
  - This branch's ADR-0054 (rc.3 model revision 2) and ADR-0055 (the sweep)
    share numbers with that stack's ADR-0054 (rc.4 campaign) and ADR-0055
    (rc.5 model).
  - Two sandbox branches also use ADR-0055 (`sandbox-lifecycle-model`) and
    ADR-0058, and EXP-0054 and EXP-0055.
  - The highest number used on any branch is ADR-0058 and EXP-0060, so this
    ADR takes 0059 and its note EXP-0061.

## Decision (proposed)

### 1. Pins kept

These pins and their committed predictions stay as **historical regression
evidence**, never edited:

- `computemesh-1.3.0-rc.3` and `+m2` (ADR-0053, ADR-0054 here);
- the rc.4 pin;
- the rc.5 to rc.7 pins once integrated.

A later model is a new name; an earlier name's behaviour never changes. This
is the parity rule the campaign has kept since ADR-0052. None of these pins is
an acceptance pin, and Alpha 001 pins stay frozen.

### 2. Build on the existing rc.7 model, not a second one

The rc.9 model reuses the rc.7 model's rules. A parallel rc.4–rc.7 derivation
on this branch would be a competing model of the same code, which the Noetform
directive rules out ("Inspect existing implementations before introducing new
abstractions").

That needs the earlier stack on this branch first, in three steps:

- **G1, verify it independently** before relying on it:
  - its tests pass here (done, EXP-0061);
  - each committed rc.4–rc.7 prediction is reproduced byte for byte from its
    scenario file;
  - each committed differential is recomputed from its committed
    observations, where those are in the repository.

  Anything not reproduced is reported, not fixed silently.
- **G2, integrate** by merging (not rebasing) the rc.5 stack branch into the
  development branch:
  - code conflicts are resolved so that both stacks' tests pass, and every
    committed prediction on both sides stays byte-identical;
  - colliding documents are renumbered on integration, leaving the accepted
    ADRs here in place: their ADR-0054 becomes ADR-0060 and their ADR-0055
    becomes ADR-0061, while 0056 and 0057 keep their numbers;
  - every link is updated, and each renumbered file records its original
    number and branch;
  - the sandbox branches are out of scope: their collisions are listed for
    whoever integrates them.
- **G3, mark provenance.** Each integrated document gets a line saying it was
  produced by an earlier session and what this session re-checked in G1.

### 3. The rc.9 pin

- **Identity.** `computemesh-1.3.0-rc.9`, source
  `computemesh@e4a7c96… (1.3.0-rc.9)`. Its rules are the rc.7 model's, read
  again from `e4a7c96` with the comment-only diff recorded.
- **Scenarios.** `rust/differential/rc9/` is `rc7/` with the model renamed,
  plus §5's scenarios.
- **No silent reuse.** Before the pin is added, a recorded check confirms that
  `git diff aceac04 e4a7c96 -- src` has no non-comment line. If a later rc.9
  re-tag changes `src/`, the pin is not reused.

### 4. The oracle: rc.9's two-level bound

`s3b-restart-bound` stays for rc.5 to rc.7 exactly as built.

rc.9 gets a new check, `s3c-restart-bound`, applied per replica and summed for
the service:

- **The tight level.** If, at observation, the replica's latest start is still
  running, or the service was stopped while it ran:
  `starts − 1 ≤ restarts ≤ starts − 1 + k`.
- **The loose level.** If a restart is due but not started, because the
  replica is in backoff, waiting for a worker, or the service was stopped in
  that gap: `starts − 1 ≤ restarts ≤ starts + k`.
- **k.** As ADR-0057 §3 reads it on that stack: the dispatches lost between
  commit and spawn. An answered pre-start failure is not in k. That reading
  still needs the owner's confirmation, as ADR-0057 says.

The model knows each replica's state at the observation tick. The harness must
report it per replica, from `cmesh job --json` (`replica_status`, and whether
a start is pending). If it cannot, the check is `not_modelled` for that run,
never `agree`.

### 5. New scenarios for the gap rc.9 documents

- **`service-stop-during-backoff`.** One replica exits quickly and the service
  is stopped during its backoff. rc.9 predicts `restarts = starts`. `s3c` holds
  at the loose level; `s3b` would fail.
- **`service-two-replicas-backoff`.** Two replicas exit and the service is
  stopped while both wait. The value is two ahead, so the allowances add.
- **A control.** The same as the first, stopped while the replica runs. `s3c`
  holds at the tight level, and `restarts = starts − 1`.

### 6. The harness and the runs

- **The branch.** A new ComputeMesh branch, `claude/differential-harness-1.3.0-rc.9`,
  takes the rc.7 harness (`41036f5`) onto `e4a7c96`, adds §5's scenarios and
  the per-replica state, and goes on its own **draft** pull request.
- **Limits.** Nothing in `src/` changes, nothing is merged, and no
  `candidate/*` ref, release branch, ledger or CodeProof pin is touched.
- **Runs.**
  - 10 runs per scenario in Linux CI, with artifacts kept 30 days or 90 for a
    milestone;
  - the same on macOS on the owner's machine.
- **Triage.** By ADR-0052 §7 plus kind 5. A real defect becomes a CodeProof
  regression contract for the maintainer's review, never a widened prediction.

### 7. The Windows concern

The health-check failure (EXP-0061 Part 2) is kept separate from the
campaign's verdicts. Chronos does not model Windows process trees. It stays an
open acceptance concern for ComputeMesh 1.3. The test-only diagnostic EXP-0061
proposes needs its own authorization.

### 8. PR #17

ComputeMesh draft PR #17 stays the rc.3 campaign's record and is not re-based
to rc.9. Its description is updated to point here and to EXP-0061, and to state
the Windows concern as open.

## Consequences

- **Gains.** One model lineage, rc.3 to rc.9, with every earlier pin
  reproducible. rc.9's new contract is tested where it differs: the gap.
- **Costs.**
  - G1 and G2 are real work: a merge of about 4,650 lines of Rust and data,
    and conflict resolution.
  - The renumbering touches documents that another session wrote and the
    owner may already have read under their old numbers.
- **Risks.**
  - **Unverified prior work.** If G1 finds a prior prediction that does not
    reproduce, the rc.9 work waits for that to be triaged.
  - **Missing harness state.** If the harness cannot see a replica's backoff
    state, `s3c` stays `not_modelled` on the gap scenarios. That is honest, but
    it is weaker evidence.

## Questions for the owner

1. **Base.** Integrate the earlier sessions' rc.4–rc.7 stack into this branch
   (G1–G3), rather than model rc.4–rc.7 again here? This is recommended.
2. **Numbering.** Renumber their ADR-0054 and ADR-0055 to ADR-0060 and
   ADR-0061 on integration, keeping the accepted ADR-0054 and ADR-0055 here?
3. **k.** Confirm ADR-0057 §3's reading for rc.9: an answered pre-start
   failure is not in k.
4. **Windows.** Authorize the test-only diagnostic draft pull request
   (EXP-0061) and its roughly 30 Windows runner jobs?

## Relationships

- [ADR-0052](0052-computemesh-real-system-differential.md) (the rules
  and §7 kinds)
- [ADR-0053](0053-computemesh-1.3-differential-campaign.md) (the rc.3 campaign
  and kind 5)
- [ADR-0054](0054-computemesh-rc3-model-revision-2.md) and
  [ADR-0055](0055-computemesh-cancel-kill-sweep.md) (this branch's accepted
  rc.3 work)
- [EXP-0052](../06-experiments/EXP-0052-computemesh-1.3-preliminary-findings.md)
  (D-1 and D-2 first seen)
- [EXP-0061](../06-experiments/EXP-0061-computemesh-rc9-reconciliation-and-windows.md)
  (the reconciliation, and the Windows record)
