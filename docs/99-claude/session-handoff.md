---
title: "Current session handoff"
type: reference
status: verified
created: 2026-10-17
updated: 2027-01-02
tags: [chronos]
---

# Current session handoff

## Latest (2027-01-02, campaigns say what nobody saw)

- **The owner said yes to a comparison that reports missing measurements.** [ADR-0074](../05-decisions/0074-commit-names-of-64-digits.md#added-2027-01-02-what-nobody-saw) has the rule, [EXP-0124](../06-experiments/EXP-0124-what-campaigns-passed-over.md) the result for the 15 recorded campaigns.
- **Write new campaign files as `chronos-campaign/3`,** with `not_seen` filled before the runs. Versions 1 and 2 keep their results, and the command prints what they passed over.
- **Found on the way:** the two ComputeMesh campaigns never compared exit codes. A next one needs `chronos-observation/2` from its harness.
- **An [AI review](../06-experiments/ai-review-campaign-version-3.md) found three errors, corrected.** The corrections were not reviewed again.
- **Waiting for the owner:** whether version 3 is proposed in IntelligenceOS, and the points of the section below.

## Before (2027-01-02, ComputeMesh's repair of the lost stop holds)

- **The owner's "Do all three" is finished:** old drafts closed, CodeProof tested, ComputeMesh tested.
- **[ADR-0078](../05-decisions/0078-computemesh-1.7.0-restart-repair.md) is done** ([EXP-0122](../06-experiments/EXP-0122-computemesh-1.7.0-predictions.md), [EXP-0123](../06-experiments/EXP-0123-computemesh-1.7.0-campaign.md)): 309 of 310 runs as predicted at the released 1.7.0. `C1-1` has a fixed side.
- **The [AI review](../06-experiments/ai-review-computemesh-1.7.0.md) found what no scenario tried:** after a failed stop, the clean-up of finished jobs deletes the service for good (`C1-2`, not in the corpus, because no model has the clean-up). The owner has a [report](../06-experiments/computemesh-1.7.0-report.md) to paste.
- **Fixed now:** the model `computemesh-1.7.0`, `rust/differential/1.7.0/` (31), `data/exp-0122/`, the campaign file, the observations in `data/exp-0123/` and `data/exp-0123-control/`, and the harness at `28f719d` in the draft [computemesh#79](https://github.com/Marioiubas/computemesh/pull/79).
- **Run 9 of `service-stop-not-saved-short-hold` stays inconclusive.** Do not run it again to replace it.
- **Waiting for the owner:** the reports for CodeProof, ComputeMesh, IntelligenceOS and Constellation; whether Chronos stays public; the harness drafts; Chronos pull request 6.

## Before (2027-01-01, CodeProof's repairs hold)

- **The owner said "Do all three":** close eight old ComputeMesh drafts (done, branches kept), test CodeProof's repaired log (done), then ComputeMesh's repaired restart fault C1-1 (next, at the release 1.7.0).
- **[ADR-0077](../05-decisions/0077-codeproof-log-repaired.md) is done** ([EXP-0120](../06-experiments/EXP-0120-codeproof-repaired-log-model.md), [EXP-0121](../06-experiments/EXP-0121-codeproof-log-repaired-campaign.md)): 819 of 820 runs as predicted at 1.0.0-rc.14. `CPL-1` to `CPL-4` have a fixed side, and the corpus has 38 entries.
- **The [AI review](../06-experiments/ai-review-codeproof-log-repaired.md) found what no scenario tried:** a killed writer's lock stops others on the same host when `HOSTNAME` differs. The owner has a [report](../06-experiments/codeproof-log-repaired-report.md) to paste.
- **Fixed now:** `rust/differential/codeproof-1.0.0-rc.14/` (82), `data/exp-0120/`, the campaign file, the 820 observations, and the harness at `245fec40` in the draft [codeproof#63](https://github.com/Marioiubas/codeproof/pull/63). A change to the model is `+m2`; a change to the harness is a new revision.
- **The run that could not be judged stays so.** Do not run it again to replace it.

## Before (2027-01-01, the IntelligenceOS campaign is finished)

- **W5 is done** ([EXP-0119](../06-experiments/EXP-0119-intelligenceos-campaign-triage.md)). The one miss is an error of the model. `IO-1` to `IO-11` are in the corpus; only `IO-11` (the gap in `w1`) is still open.
- **An [AI review](../06-experiments/ai-review-intelligenceos-runs.md) supports the runs and corrected EXP-0118.** What hid the miss was the thread that the harness stops, and not its rule. `w11` does not look at NeuralSurgeon's records: a training can leave half of its record.
- **Use the models `+m4` for new work.** `+m1` to `+m3`, `data/exp-0117/` and `data/exp-0118/` stay as recorded.
- **Fixed now:** `rust/differential/intelos-control-small/` (14), `rust/differential/intelos-control-answers/` (36), and `data/exp-0119/`.
- **The harness is `63633ba`** in the draft [IntelligenceOS#23](https://github.com/Marioiubas/intelligenceos/pull/23), with 79 scenarios. Its last two changes have not been reviewed. It refuses a build that another harness made: run `build.sh` again after a change.
- **The owner has a [report](../06-experiments/intelligenceos-campaign-report.md) to paste.**
- **The five campaigns of Phase 3 are finished.** What comes next is the owner's choice. The open points are in the backlog.

## Before (2027-01-01, the runs of IntelligenceOS)

- **W4 of [ADR-0076](../05-decisions/0076-intelligenceos-control-campaign.md) is done** ([EXP-0118](../06-experiments/EXP-0118-intelligenceos-control-runs.md)): 12,040 runs, and 616 of 617 scenarios as predicted at both commits. Its data in `docs/06-experiments/data/exp-0118/` stays as recorded.
- **One prediction did not come out, and stays:** `chains-from-the-api-11`, at both commits. The control API takes the next request before the answer to the one before is out. The model `+m3` lets it wait, and so did the reviewer's model. `the_runs_are_as_recorded` expects the 40 discrepancies at each commit: do not silence them.
- **The model `+m3` must not be used for the control API any more** where an answer is held back. A corrected one is `+m4`. The harness's rule about it was blamed here at first. That was wrong (EXP-0119).
- **The campaign does not ask for 25 of 98 safeguards** (EXP-0118, `damages.csv`). W2's known scenarios ask for 23 of them. Do not claim them for the campaign.
- **W5 followed.**

## Before (2027-01-01, predictions for how IntelligenceOS decides)

- **W3 of [ADR-0076](../05-decisions/0076-intelligenceos-control-campaign.md) is done** ([EXP-0117](../06-experiments/EXP-0117-intelligenceos-control-predictions.md)): 617 scenarios in `rust/differential/intelos-control/`, 587 and 617 predictions in `docs/06-experiments/data/exp-0117/predictions/`, two campaign files. **Nothing of it may change.**
- **The models are `intelos-control-209ae9f+m3` and `intelos-control-f9a021b+m3`.** Those without a suffix and `+m2` stay as recorded.
- **The harness is `5d3a7ea`** in the draft [IntelligenceOS#23](https://github.com/Marioiubas/intelligenceos/pull/23), not `675ed8e`.
- `split_the_observations` in `rust/tests/intelos_campaign.rs` makes the harness's files fit `chronos campaign`.
- **For IntelligenceOS's owner:** without `max_age` an evaluation from the future counts, although two documents promise otherwise.

## Before (2027-01-01, a harness for how IntelligenceOS decides)

- **W2 of [ADR-0076](../05-decisions/0076-intelligenceos-control-campaign.md) is done, and its CI is green** ([EXP-0115](../06-experiments/EXP-0115-intelligenceos-control-harness.md)). The harness is the draft pull request [IntelligenceOS#23](https://github.com/Marioiubas/intelligenceos/pull/23), at `675ed8e`. It stays a draft. Nothing allows a merge.
- **All 68 scenarios are known results for W3.** 29 are in `rust/scenarios/intelos/`; 39 and `ways.json` are in `docs/06-experiments/data/exp-0115/`.
- **W3 was to use the models `intelos-control-209ae9f+m2` and `intelos-control-f9a021b+m2`** ([EXP-0116](../06-experiments/EXP-0116-intelligenceos-record-times.md)). The program takes the time of a record before it waits for its turn to write. The models of W1 stay as recorded. The 1,900 scenarios of EXP-0116 are known results too.
- **What the harness cannot try is listed in its README.** W3 must not claim anything about it.

## Before (2027-01-01, a model of how IntelligenceOS decides)

- **W1 of [ADR-0076](../05-decisions/0076-intelligenceos-control-campaign.md) is done** ([EXP-0114](../06-experiments/EXP-0114-intelligenceos-control-model.md)): `intelos-control-209ae9f` and `intelos-control-f9a021b` in `rust/src/intelos/`, 18 checks, 29 scenarios in `rust/scenarios/intelos/`. **They stay as recorded;** a changed commit of IntelligenceOS gets a new name.
- **IntelligenceOS's pull request 21 is merged** as `f9a021b`, on the owner's word. That word was for this merge only.
- **Open at `f9a021b`:** `w1`, when the data or the age change between look and record; `w13` and `w18`, which its documents except. The maintainer decides about the first.
- **Next was W2,** the harness. To hold a program at a named read, a small preloaded library was enough. Release it at the moment that the scenario says, and give it its own clock.
- **For `w6` and `w9` the reviewer must have written neither side,** since an agent of Chronos wrote the posture groups.

## Before (2026-12-31, the repair of IntelligenceOS)

- **[ADR-0076](../05-decisions/0076-intelligenceos-control-campaign.md) is accepted, with all recommended answers. No model is built.**
- **Ten findings, T1 to T10, stay private until their repair is merged.** Do not write their steps into this repository or into IntelligenceOS before that. Then they go into ADR-0076.
- **The repair holds on Linux at `297a85b`** ([EXP-0113](../06-experiments/EXP-0113-intelligenceos-repair-on-linux.md)), with the two gaps of `763883e` closed. It is IntelligenceOS's draft pull request 21, which belongs to its own session. The owner decides about the merge.
- **Next:** after the merge write the findings and both gaps into ADR-0076 and EXP-0113. Then, on the owner's word, W1. The second model is the merged commit.
- **To repeat the trials:** build `209ae9f` from `git archive`. A small preloaded library can make reads or writes of the ledger fail, or shift the clock. Keep the gateway's log off the disk that is made to fail.

## Before (2026-12-31, the Constellation campaign is finished)

- **K5 is done** ([EXP-0112](../06-experiments/EXP-0112-constellation-campaign-triage.md)). No discrepancy, no new fault. `CN-1` to `CN-9` are in the corpus; only `CN-7` (T7) is still open.
- **An [AI review](../06-experiments/ai-review-constellation-campaign-runs.md) found the data sound and EXP-0111 too strong.** EXP-0111 is corrected. The harness's prices keep the executor away from failed devices, and `k4` has another rule at each commit.
- **The owner has a [report](../06-experiments/constellation-campaign-report.md) to paste.** It has T7, one question, and four safeguards that no test holds.
- **Fixed now:** `rust/differential/constellation-exec-small/` and `data/exp-0112/`.
- **The plan for IntelligenceOS followed.**

## Before (2026-12-31, the runs of Constellation's executor)

- **K4 is done** ([EXP-0111](../06-experiments/EXP-0111-constellation-campaign-runs.md)): 9,890 runs, no discrepancy, no run without a result. At `f38e3d1` only T7 shows, in seven schedules. The data in `data/exp-0111/` is fixed now.
- **K5 followed.** The only open failure is T7.
- **What the runs do not show** is on the page: much is "not observable" through the command-line program, and ten equal runs are one result.

## Before (2026-12-31, the predictions for Constellation's executor)

- **K3 is done** ([EXP-0110](../06-experiments/EXP-0110-constellation-predictions.md)): 246 scenarios in `rust/differential/constellation-exec/`, 474 predictions in `data/exp-0110/predictions/`, four campaign files `rust/campaigns/constellation-exec-*.json`. **All of it is fixed now.**
- **K4 followed:** 9,890 runs with the harness at `728e628`. The programs must have the digests in the campaign files, and those depend on the folder they were built in. `split_the_observations` in `rust/tests/constellation_campaign.rs` turns the harness's output into the files that `chronos campaign` reads.
- **Count "not observable" in K4** and say how many; the comparison passes over it. Four predicted failures can never be seen; EXP-0110 names them.
- **For the maintainer, no fault:** a run without a recovery left fails even if every output is there (`too-late-*`).
- **T7 is still open** at Constellation's maintainer.

## Before (2026-12-31, the harness for Constellation's executor)

- **K2 is done** ([EXP-0109](../06-experiments/EXP-0109-constellation-harness.md)). The harness is the draft [Marioiubas/constellation-phase0#3](https://github.com/Marioiubas/constellation-phase0/pull/3), branch `fault-schedule-harness`, `728e628`. Do not merge it without the owner's word.
- **It lives in `harness/fault-schedule/`.** Constellation's CI compares `docs/phase0`, `tools`, `src`, `results` and `tests` with an old commit, so nothing may go there.
- **Next, on the owner's word: K3.** The 19 scenarios and the 300 schedules of the review ([list](../06-experiments/data/exp-0109/schedules-of-the-review.jsonl)) are known already. K3 should have schedules in which one recovery too few shows, and one where memory is freed before the device's queue is empty: no scenario notices either today.
- **The comparison passes over `not_observable` in silence.** Count those verdicts and say how many there were.
- **T7 is still open** at Constellation's maintainer.
- **A mutated harness can fill the memory.** Run such copies under `ulimit -v`.

## Before (2026-12-31, the model of Constellation's executor)

- **K1 is done** ([EXP-0108](../06-experiments/EXP-0108-constellation-executor-model.md)): `constellation-exec-0a79ab6` and `constellation-exec-f38e3d1`, in `rust/src/constellation/`. They stay as recorded; another commit is another name.
- **The owner merged the repair:** `runtime-rust` is `b899cec`, with the same files as `f38e3d1`. The pin stays `f38e3d1`.
- **T7 is for the maintainer:** at `f38e3d1` a device that still has old work out gets a run's memory freed in that run. Not dangerous; the scenario is `old-work-still-out`.
- **Next, on the owner's word: K2,** the harness as a draft pull request in Constellation. It needs write access there. It should also compare the files of a task, which K1 did not, and refuse a run where `commands_not_over` is not 0.
- **To test the model fast,** build only `rust/src/constellation/` in a small crate against the built library. Several full builds at once run out of memory.

## Before (2026-12-31, all of Constellation's repairs hold)

- **T1 to T6 are repaired at `f38e3d1`** and hold on Linux ([EXP-0106](../06-experiments/EXP-0106-constellation-repair-linux.md), [EXP-0107](../06-experiments/EXP-0107-constellation-t6-linux.md)). It is [Marioiubas/constellation-phase0#2](https://github.com/Marioiubas/constellation-phase0/pull/2). The owner merges it into `runtime-rust` when its CI is green.
- **Then, on the owner's word: K1.** Two model names, `0a79ab6` and the merged commit. If a merge commit has the same files as `f38e3d1`, the tests count for it; check that with `git diff`. Checks `k4`, `k5`, `k6` and `k9` must say what counts at later tries, and a `wait` that fails is one more fault to model.
- **The model follows Constellation's decisions,** which are listed in EXP-0107.
- **The machine has little disk space.** A full build of Constellation needs about 2 GB with `CARGO_PROFILE_DEV_DEBUG=0`, and much more without.

## Before (2026-12-29, a plan for Constellation)

- **[ADR-0075](../05-decisions/0075-constellation-executor-campaign.md) is accepted, and nothing is built yet.** All five answers are as recommended.
- **The runtime is on Constellation's branch `runtime-rust`, `0a79ab6`,** not on `main`. This session can only read that repository.
- **The owner pastes the [repair request](../06-experiments/constellation-repair-request.md) into Constellation's session.** When a commit comes back, test it on Linux with the tests in the request, then build K1 with two model names: `0a79ab6` and the repaired commit.
- **The request suggests a change of the documents for T1.** Check `k4` of the ADR follows what Constellation decides. The scripts of the trials are not committed, so the harness is written anew.
- **All checks of the draft [Marioiubas/NeuralSurgeon#16](https://github.com/Marioiubas/NeuralSurgeon/pull/16) passed at `bf580dc`.**

## Before (2026-12-29, the NeuralSurgeon campaign is finished)

- **N5 is done,** on the owner's word ([EXP-0105](../06-experiments/EXP-0105-neuralsurgeon-campaign-triage.md)). None of the six differences is a fault of NeuralSurgeon. `NS-1` to `NS-7` are in the corpus, all repaired. No new fault.
- **An [AI review](../06-experiments/ai-review-neuralsurgeon-campaign-runs.md) supports the runs** and says that most agreements do not show that a repair was tested. EXP-0104 says so now.
- **The harness is repaired** in the draft [Marioiubas/NeuralSurgeon#16](https://github.com/Marioiubas/NeuralSurgeon/pull/16). Do not merge it without the owner's word.
- **The owner has a [report](../06-experiments/neuralsurgeon-campaign-report.md) to paste.** T20 is its last, optional part.
- **Does not change from now on:** the eight scenarios in `rust/differential/neuralsurgeon-run-small/` and `data/exp-0105/`, besides everything of N3 and N4. The four published models still accept Ctrl-C without a scheduler; a later model must refuse it.
- **Next, each on the owner's word:** missing measurements as gaps in the comparison; CodeProof rc.8 or later.

## Before (2026-12-29, the NeuralSurgeon campaign has run)

- **All three hold at `afa2700`,** NeuralSurgeon's `main` ([EXP-0101](../06-experiments/EXP-0101-neuralsurgeon-last-steps-linux.md)).
- **The fourth model, `neuralsurgeon-run-afa2700`, is built** ([EXP-0102](../06-experiments/EXP-0102-neuralsurgeon-kept-model.md)) and found T20: an analysis can take a run for dead that was only busy, and save when it has trained on and ended. A run whose end stands still after its last heartbeat gives the same. It is small, and more a gap of `FORMAT.md` than a fault. The owner has not been asked yet whether to report it.
- **N3 has begun,** on the owner's word: generated schedules, predictions and the campaign file, all committed before any run. First came commits with 64 digits ([ADR-0074](../05-decisions/0074-commit-names-of-64-digits.md)); the draft in IntelligenceOS is [Marioiubas/intelligenceos#20](https://github.com/Marioiubas/intelligenceos/pull/20). Then a fourth model, of `afa2700`, and the harness for it. The first 59 scenarios were reviewed, and ten predictions were wrong ([AI review](../06-experiments/ai-review-neuralsurgeon-predictions.md)). Now there are 163 scenarios, 222 predictions and two campaign files ([EXP-0103](../06-experiments/EXP-0103-neuralsurgeon-predictions.md)), and a silent check is a gap in `chronos-campaign/2`. The reviewer looked twice more: no wrong prediction is left that it could find, and 14 pauses were replaced because nobody met them. **N3 is finished.**
- **N4 is done,** on the owner's word: 2,220 runs of the real program, all of them count ([EXP-0104](../06-experiments/EXP-0104-neuralsurgeon-campaign-runs.md)). No check fails at `afa2700`. Four scenarios do not agree; the first look says harness or simulator. The predictions, the campaign files and `data/exp-0104/` do not change from now on.

## Before (2026-12-28, a harness for the real NeuralSurgeon)

- **N2 is done.** It is the draft pull request [Marioiubas/NeuralSurgeon#16](https://github.com/Marioiubas/NeuralSurgeon/pull/16) ([EXP-0100](../06-experiments/EXP-0100-neuralsurgeon-harness.md), [AI review](../06-experiments/ai-review-neuralsurgeon-harness.md)). All 318 runs agree with the models, here and in Linux CI.
- **Do not merge it.** The owner has allowed a draft only.

## Before (2026-12-28, a model of NeuralSurgeon's repaired `main`)

- **The third model, `neuralsurgeon-run-1c74c4f`, is built** ([EXP-0099](../06-experiments/EXP-0099-neuralsurgeon-settled-model.md), [AI review](../06-experiments/ai-review-neuralsurgeon-settled-model.md)). The three models and their 39 scenarios do not change from now on.
- **The owner has the [sixth request](../06-experiments/neuralsurgeon-sixth-request.md) to paste:** T17 to T19, rare and not urgent.
- **EXP-0098 is corrected.** Its first version said that no request was needed, and one part of its trials had no heartbeat.
- **Next, on the owner's word: N2,** a harness as a draft pull request in NeuralSurgeon. It needs write access there, and a way to stop a process at a named step without changing `neuralsurgeon/`. Before N3, commits with 64 digits in the campaign formats.

## Before (2026-12-28, NeuralSurgeon's T15 and T16 tested)

- **Both hold at `1c74c4f`,** NeuralSurgeon's `main` ([EXP-0098](../06-experiments/EXP-0098-neuralsurgeon-findings-file-linux.md)). No fault that was reported before is open.
- **Next:** a third model name, `neuralsurgeon-run-1c74c4f`. The owner chose to have T15 and T16 repaired before it. Then N2, which needs write access to NeuralSurgeon.

## Before (2026-12-27, NeuralSurgeon's repair for runs that end early tested)

- **T13 holds at `c19281c`, and T14 for what was reported** ([EXP-0097](../06-experiments/EXP-0097-neuralsurgeon-early-end-linux.md)). NeuralSurgeon's pull request 13 was merged before the test; `main` is `a823496` with the same files.
- **T15 and T16 are left,** both small ([fifth request](../06-experiments/neuralsurgeon-fifth-request.md), for the owner to paste).
- **Next, on the owner's word:** a third model name for the repaired commit, `neuralsurgeon-run-<commit>`, then N2. The two models that exist stay as recorded. N2 needs write access to NeuralSurgeon.

## Before (2026-12-27, a model of NeuralSurgeon's run record)

- **N1 of [ADR-0073](../05-decisions/0073-neuralsurgeon-run-record-campaign.md) is done** ([EXP-0096](../06-experiments/EXP-0096-neuralsurgeon-run-record-model.md)). Two models, `neuralsurgeon-run-6f4e202` and `neuralsurgeon-run-de4f368`, in `rust/src/neuralsurgeon/`, with 32 scenarios. They stay as recorded; a later commit gets a new name.
- **T13 is to be repaired, and T14 answered** ([fourth request](../06-experiments/neuralsurgeon-fourth-request.md), for the owner to paste). A run ended by `stop`, `max_steps` or an error resumes with the wrong learning rate, silently. An [AI review](../06-experiments/ai-review-neuralsurgeon-model.md) found both.
- Two failures that the older model showed first, a registered adapter without files and an empty file under its final name, are gone in the merged commit.
- **After the repair, on the owner's word: N2,** a harness as a draft pull request in NeuralSurgeon. This session has only read access there. The harness needs a way to stop a process at a named step without changing `neuralsurgeon/`.
- **Before N3** the campaign schema in IntelligenceOS, and `campaign_run.rs` and `corpus_run.rs` here, must take commits with 64 digits.

## Before (2026-12-27, NeuralSurgeon's repair for leftover gradients tested)

- **All repairs hold at NeuralSurgeon's `6264cbb`** ([EXP-0095](../06-experiments/EXP-0095-neuralsurgeon-leftover-gradients-linux.md)), and nothing is left to ask for. Next: the owner merges its pull request 12, then N1 of [ADR-0073](../05-decisions/0073-neuralsurgeon-run-record-campaign.md), the model, of the merged commit. Nothing of it is built.
- **Before building, look at what else was merged.** The branch `claude/friendly-thompson-co74i6` moves on; T8 and T9 are only there.

## Before (2026-12-27, NeuralSurgeon's repair for several optimizers tested)

- **T10 is repaired at NeuralSurgeon's `4ca0d92`, and the earlier repairs still hold** ([EXP-0094](../06-experiments/EXP-0094-neuralsurgeon-two-optimizers-linux.md)). Its pull request 12 is not merged.
- T11 and T12 were open then: gradients that are left over could be missing from a snapshot, without a warning. The owner had the [third request](../06-experiments/neuralsurgeon-third-request.md) to paste. Next: test that repair, the owner merges, then N1, the model, of the merged commit.
- **Nothing of [ADR-0073](../05-decisions/0073-neuralsurgeon-run-record-campaign.md) is built.**

## Before (2026-12-27, NeuralSurgeon's repair tested)

- **[ADR-0073](../05-decisions/0073-neuralsurgeon-run-record-campaign.md) is accepted, and nothing is built.** NeuralSurgeon repaired what the [repair request](../06-experiments/neuralsurgeon-repair-request.md) names, and it holds ([EXP-0093](../06-experiments/EXP-0093-neuralsurgeon-repair-linux.md)). The owner has the [second request](../06-experiments/neuralsurgeon-second-request.md) to paste, for T10. Next: the owner merges, test T10, then N1, the model, of the merged commit.
- T10 was open then: a snapshot of a training with two optimizers held the second one's weights from the step before.
- **The trials were made on NeuralSurgeon's `6f4e202`.** Its branch `claude/friendly-thompson-co74i6` changes only `personalize/` inside the package. Look again before building.
- **The Chronos repository is public,** although `CLAUDE.md` says to keep GitHub private. It seems to have been so since it was made. Nothing was changed; the owner decides.

## Before (2026-12-26, a model of Sandbox's newest `main`)

- **The fifth model, `sandbox-authority-5cf2305`, is built** ([EXP-0092](../06-experiments/EXP-0092-sandbox-once-model.md), [AI review](../06-experiments/ai-review-sandbox-once-model.md)). Nothing was found, and there is nothing to report to Sandbox.
- **It describes `80cfd08` too:** `code/crates/` is the same there. Look at that folder first when `main` moves on.
- **The five models, and the files in `data/exp-0092/`, do not change.** A repaired or changed commit gets a new model.
- AegisQ waits for gate P0a and for code.

## Before (2026-12-26, S5: a review, three entries, a report)

- **The Sandbox campaign is finished** ([EXP-0091](../06-experiments/EXP-0091-sandbox-campaign-triage.md), [report](../06-experiments/sandbox-authority-report.md)). Nothing is left to repair at `169912a`.
- **An [AI review](../06-experiments/ai-review-sandbox-campaign-runs.md) corrected what S4 had claimed.** Read it before you quote a number of the campaign.
- **Merged on 2026-12-26, on the owner's word:** [Sandbox pull request 39](https://github.com/Marioiubas/sandbox/pull/39), the test that the report suggests (`11383af`), and then [34](https://github.com/Marioiubas/sandbox/pull/34), the harness and the campaign (`5cf2305`). What is said below about 34 as a draft is history.
- **Sandbox's CI at `11383af` failed in two jobs,** and neither points at the test. On macOS 26 `on_time::a_lease_ends_on_time_while_the_attempts_own_row_waits_for_the_log` gave up with "this machine is too slow for the test"; that run took 77 s instead of 64 to 67. In `real-mcp`, `api.github.com` was resolved to a loopback address, which the broker refuses. Both jobs passed at `5cf2305`, as did all the others. The timing test can fail again on a slow machine.
- **The files in `rust/differential/sandbox-authority-small/` and `data/exp-0091/` do not change.**

## Before (2026-12-26, S4: the runs)

- **S4 is done:** 1,320 runs on GitHub, no discrepancy ([EXP-0090](../06-experiments/EXP-0090-sandbox-campaign-runs.md)). The runs in `docs/06-experiments/data/exp-0090/` do not change either.
- **Do not put the label `chronos-campaign` on Sandbox's pull request 34 again.** It would start a second campaign. The first one is run 51958886783.

## Before (2026-12-26, S3: predictions before any run)

- **S3 is done:** 46 scenarios, 132 predictions and three campaign files ([EXP-0089](../06-experiments/EXP-0089-sandbox-predictions.md), [AI reviews](../06-experiments/ai-review-sandbox-predictions.md)). **They do not change,** nor do the files in `rust/differential/sandbox-authority/` and `rust/campaigns/sandbox-authority-*.json`.
- **Draft [Sandbox pull request 34](https://github.com/Marioiubas/sandbox/pull/34) is at `31e3108`:** one line more in the harness, and Sandbox's newest `main` merged in. That `main` has changed how sessions are told of a revocation, and has no model yet.

## Before (2026-12-26, S2: a harness in Sandbox)

- **S2 is built:** draft [Sandbox pull request 34](https://github.com/Marioiubas/sandbox/pull/34), branch `claude/chronos-authority-harness`, last commit `d563d3e` ([EXP-0088](../06-experiments/EXP-0088-sandbox-authority-harness.md), [AI reviews](../06-experiments/ai-review-sandbox-harness.md)). Never merge it; the owner does.
- **GitHub's results at `be1aecf` are compared:** no discrepancy. Its job was red because the machine stood still in two runs. `d563d3e` repeats such runs.
- **Then S3,** on the owner's word. Predictions are committed before any run. Leave room between steps ([ADR-0070](../05-decisions/0070-sandbox-authority-campaign.md)).
- **Sandbox pull request 33 is merged** (`1252ed7`). On Linux it is the same daemon as `169912a`, so it needs no new model.
- **CodeProof says that rc.8 repairs the four log faults.** Untested here. [Pull request 63](https://github.com/Marioiubas/codeproof/pull/63) has the newest `main` merged in (`3d9e03e`).

## Before (2026-12-26, T19 to T21 are repaired)

- **`e0d1d84` holds on Linux** ([EXP-0086](../06-experiments/EXP-0086-sandbox-fifth-repair-linux.md), [AI review](../06-experiments/ai-review-sandbox-fifth-repair.md)). **The owner decided on 2026-12-26 that it is published as a draft pull request,** by Sandbox's session and not from here. That is the draft [Sandbox pull request 33](https://github.com/Marioiubas/sandbox/pull/33). **Its last commit `169912a` holds on Linux too.** The owner decides about the merge. If the branch gets another commit, test that one.
- **The fourth model, of `169912a`, is built** ([EXP-0087](../06-experiments/EXP-0087-sandbox-row-on-model.md), [AI review](../06-experiments/ai-review-sandbox-row-on-model.md)). Nothing was found. **S2 is next:** it needs the owner's yes and write access to Sandbox. The four models stay as they are.
- **GitHub's checks run again,** and pass on pull request 6 (`abeb677`) and on this branch (`1591b2d`). Red is a real failure from now on.
- **Pull requests 2 and 4 are closed,** by the owner's decision. Their branches stay.
- **A copy of Sandbox must not lie under `/tmp` for its tests:** the sandbox hides that folder.

## Before (2026-12-25, the first part for `main`)

- **[ADR-0072](../05-decisions/0072-landing-the-work-branch.md) is proposed:** this branch lands on `main` in parts. **Part 1 is the draft [pull request 6](https://github.com/Marioiubas/chronos/pull/6)**,
  branch `claude/envelope-first`. Never merge it; the owner does.
- **Part 2a is next, after part 1 is merged.** Each part that brings a reader (charts, scenario files, predictions, campaigns) takes its kind out of `unread` in `rust/src/evidence/verify.rs`, and out of the case for it in `rust/tests/refusals.rs`,
  which is only on part 1's branch.
- **IntelligenceOS pull request 17** says what the first reader of a campaign result must do: no result is a pass, and `gaps` alone says whether a campaign is complete. It stays a draft until something reads the format.

## Before (2026-12-25, Sandbox's second to fourth repair tested on Linux)

- **`0c6b0cf` holds for T1 to T11** ([EXP-0081](../06-experiments/EXP-0081-sandbox-second-repair-linux.md)). It is private and local; never push it from here.
- **T12, Linux only, is older than the repair:** the thread that ends attempts waits up to 2 s for a session's cgroup to empty, so others end late. The public `main` is worse.
- **The [AI review](../06-experiments/ai-review-sandbox-second-repair.md) is answered:** ready with corrections. T13 to T15 are more. The owner decided that T12 to T15 are repaired first
  ([third request](../06-experiments/sandbox-authority-third-request.md)).
- **`66b7442` repairs T12 to T15, and all hold** ([EXP-0082](../06-experiments/EXP-0082-sandbox-third-repair-linux.md)). One new fault, T16: an attempt that ends less than a second before its `wall_secs` can be reported `timed_out`.
  The [AI review](../06-experiments/ai-review-sandbox-third-repair.md) found it too, and T17 (MCP calls through pipes hang on this kernel) and T18 (a stuck teardown holds up revocations), both older.
  The owner decided that all three are repaired first, and has the [fourth request](../06-experiments/sandbox-authority-fourth-request.md) to paste.
- **`f70807d` repairs T16 to T18, and all hold**, T1 to T15 too ([EXP-0083](../06-experiments/EXP-0083-sandbox-fourth-repair-linux.md)). The [AI review](../06-experiments/ai-review-sandbox-fourth-repair.md) says ready with
  small corrections. The owner has the [fifth request](../06-experiments/sandbox-authority-fifth-request.md): they decided that the draft pull request is opened after
  the corrections. When they bring its number and last commit, test that commit and have an AI read what changed since `f70807d`.
- **Sandbox pull request 27 is merged** (`main` at `4ede5de`, same tree as `a207ee2`, tested on Linux, [EXP-0084](../06-experiments/EXP-0084-sandbox-draft-pull-request-linux.md), [AI review](../06-experiments/ai-review-sandbox-draft-pull-request.md)). The
  [AI review](../06-experiments/ai-review-sandbox-last-commit.md) of `a207ee2` says good with corrections; the owner has the [seventh request](../06-experiments/sandbox-authority-seventh-request.md), not urgent. The two earlier models stay as they are.
- **The third model is built** ([EXP-0085](../06-experiments/EXP-0085-sandbox-merged-model.md), [AI review](../06-experiments/ai-review-sandbox-merged-model.md)). It shows **three new faults in the public `main`, T19 to T21, all private**: publish
  nothing about them until the owner decides. The owner has the [eighth request](../06-experiments/sandbox-authority-eighth-request.md), which replaces the seventh. When a commit comes back: test it on Linux, AI review, new model name
  (the three proposed repairs are already in `Repair`). **The owner decided on 2026-12-25 that they are repaired before S2.** S2 also needs write access to Sandbox. Whether and when the repairs are published is still the owner's decision.

## Before (2026-12-24, Sandbox's repair tested on Linux)

- **Reviews:** an AI agent that wrote neither side is enough, in all repositories ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). Never record it as a human review, and do not
  touch AegisQ's ledger.
- **All three campaigns are reviewed:** [CodeProof](../06-experiments/ai-review-codeproof-log.md), [ComputeMesh](../06-experiments/ai-review-computemesh-services.md) and
  [Sandbox](../06-experiments/ai-review-sandbox-authority.md) (private). All stand with corrections. CodeProof's corrections are posted on codeproof#63. Open: the
  [follow-up](../06-experiments/sandbox-authority-followup.md) with T5 and T7 to T11, which the owner pastes into the Sandbox session.
- **The repair** `5b294e4` (branch `audit-agreement`, on the owner's Mac, not published) holds for T1 to T4 and T6
  ([EXP-0080](../06-experiments/EXP-0080-sandbox-repair-linux.md)). **Do not push that branch**: the owner publishes it
  after T5, T7 and T8 are repaired and tested on Linux.
- **T7 and T8 are new and private.** T7: a lease is overrun while the daemon is busy or waits for its log. The
  [follow-up](../06-experiments/sandbox-authority-followup.md) for the Sandbox session has them and T5 as option B. The owner pastes it.
- **Two models now:** `sandbox-authority-b5bd38c` and `sandbox-authority-5b294e4`, one code, chosen by `Model` in `rust/src/sandbox/mod.rs`. The first must keep giving EXP-0079's
  bytes. `CHRONOS_DRAWS` and `CHRONOS_FROM` lengthen the search in `repaired_tests.rs`.
- **If T7 is repaired,** the new commit gets a third model name, or `5b294e4` is replaced before S3, and the search no longer leaves T7 out.

## Before (2026-12-24, ADR-0070 accepted, S1 done)

- **Publish nothing about T1 to T6.** Sandbox is public. The [private report](../06-experiments/sandbox-authority-private-report.md) is for the owner. They want the
  repair first: the [repair prompt](../06-experiments/sandbox-authority-repair-prompt.md) goes to the Sandbox session through them. S2 waits for the repair, for the
  owner's word on publishing, and for write access to Sandbox.
- **The model** `sandbox-authority-b5bd38c` is in `rust/src/sandbox/`, its target in `rust/src/target/sandbox.rs`, its 31 scenarios in `rust/scenarios/sandbox/`
  ([EXP-0079](../06-experiments/EXP-0079-sandbox-authority-model.md)). New checks need a control in `sandbox/control_tests.rs`. Until S3 fixes its predictions, its rules may still
  be corrected under this name; afterwards not.
- **T6** was predicted by the model and then seen on the real program. The scenarios named `untried-*` are predictions only.
- **chronos#3 and #5** are replaced. Keep their branches: Sandbox's tests name commit `e9cbd0c`.

## Before (2026-12-24, ADR-0069: L1 to L5 done)

- **The model** `codeproof-log-1.0.0-rc.5` is in `rust/src/codeproof/`, its target in `rust/src/target/codeproof.rs`, its 16
  scenarios in `rust/scenarios/codeproof/` ([EXP-0074](../06-experiments/EXP-0074-codeproof-log-model.md)). New checks need a control in
  `codeproof/control_tests.rs`.
- **The harness** is draft [codeproof#63](https://github.com/Marioiubas/codeproof/pull/63), branch `claude/chronos-log-harness`, in `tests/chronos-log/`
  ([EXP-0076](../06-experiments/EXP-0076-codeproof-log-harness.md)). The owner dropped the private report, so T1 to T5 are public. **Never merge it.** After any change
  there, `check_harness.py` has to pass.
- **The predictions are fixed.** 33 scenarios in `rust/differential/codeproof-1.0.0-rc.5/`, predictions in
  `docs/06-experiments/data/exp-0075/predictions/` ([EXP-0075](../06-experiments/EXP-0075-codeproof-log-predictions.md)). The model's rules may
  not change under its name any more; `rust/tests/codeproof_predictions.rs` compares every byte.
- **The [campaign file](../../rust/campaigns/codeproof-1.0.0-rc.5-log.json) is fixed**: harness `654e710`, CI's binary `ddb009e0…`, 33 scenarios, 10 runs each. Do not change
  anything in CodeProof's `tests/chronos-log/` now. A new harness commit needs a new campaign file, and says why.
- **L4 is done** ([EXP-0077](../06-experiments/EXP-0077-codeproof-log-campaign.md)): 330 of 330 runs, no discrepancy, CI run 51508373273 at codeproof `ad04ed0`. No later run counts as
  the campaign. In `no-delay-takeovers` run 3 the log was damaged without an added delay; its raw files are in `data/exp-0077/counterexample/`.
- **L5 is done** ([EXP-0078](../06-experiments/EXP-0078-codeproof-log-triage.md)): five causes, corpus entries `CPL-1` and `CPL-2`, minimal scenarios in
  `rust/scenarios/codeproof-minimal/`. The predictions in `data/exp-0078/predictions/` are fixed too. An agent's own triage is never acceptance.
- **The [report to the maintainer](../06-experiments/codeproof-log-report.md) is [posted on codeproof#63](https://github.com/Marioiubas/codeproof/pull/63#issuecomment-8028481669).** The CodeProof session has given
  advice, and the owner decided: causes 1 to 4 are fixed in rc.8 (ADR-0069, L5). Do not open a draft with failing tests: they come with the fix.
- **Later, only on the owner's word:** a campaign on CodeProof's fix once rc.8 has it.

## Earlier (2026-12-23, ADR-0066 accepted, P1 to P6 done)

The owner accepted [ADR-0066](../05-decisions/0066-shared-reliability-infrastructure.md) with its recommended answers:
P1 to P5 follow one another without asking, **stopping if P1 finds a wrong check**. P1 did
([EXP-0070](../06-experiments/EXP-0070-negative-controls.md)):

- **Wrong check:** `i7` did not see a job restored as cancelled after a coordinator restart and then assigned again. The
  owner approved the correction: `computemesh-1.3.0+m2` ([ADR-0067](../05-decisions/0067-i7-across-restarts.md)). The earlier
  names keep the old check. No past verdict changed.
- **P2:** a new model goes in `rust/src/target/` and its list `ALL`. No command may match on a model's name.
- **P3:** `minimize passes=2` is `rust/src/target/components.rs`. The first set of reductions never changes.
- **P4:** `explore` reads `chronos-space/2`. The generator is `rust/src/exploration/generate.rs`, the events and states
  are `rust/src/target/strikes.rs`. It found an error in check `s5`, corrected as
  `computemesh-1.3.0+m3` ([ADR-0068](../05-decisions/0068-s5-counts-the-first-report.md)). Use that name for new scenarios.
- **P5:** `rust/corpus/` has the confirmed findings, and `corpus-check rust/corpus` reruns them. A new confirmed
  finding gets an entry. The test in `rust/src/app/corpus_run_tests.rs` counts them.
- **P6:** `campaign FILE OBSERVATIONS DIR` ([EXP-0073](../06-experiments/EXP-0073-campaign-file.md)). Files go in
  `rust/campaigns/`. Commit the next one **before** its runs, with `"when": "before any run"`.
- **Proposed:** draft [IntelligenceOS#17](https://github.com/Marioiubas/intelligenceos/pull/17), adds the format to
  `contracts/`. PR #12 was merged from the owner's account on 2026-12-25 (`2e02f52`), so #17 now targets the default branch, with it merged in (`ef3d2b7`). It is not merged before it has a consumer, and then only by the owner. A change to what `campaign` reads must
  be made there too.
- **C1-1 is fixed in ComputeMesh** by its maintainer, [`c5da8ee`](https://github.com/Marioiubas/computemesh/commit/c5da8ee670f34694161bb7f391c5d18aa6f0e460), not released yet. Draft
  computemesh#42 is superseded and conflicts with `main`, which now has its tests. It was closed without merging on 2026-12-23.
- **Phase 3:** [ADR-0069](../05-decisions/0069-codeproof-log-campaign.md) is a campaign on CodeProof's transparency log. See above.
- New checks need a control in `computemesh/control_tests.rs` or `consensus/tests/controls.rs`; a test counts them.

Chronos draft PRs #3 and #5 (Sandbox models with their own formats) are left alone until the Phase 3 ADR for Sandbox.

## Earlier (2026-12-22, finding C1-1 reported to ComputeMesh)

Draft [computemesh#42](https://github.com/Marioiubas/computemesh/pull/42), from `main` at 1.4.0, adds three tests that fail on
purpose: after a cancel that did not commit and a restart, the tasks that were running stay cancelled. 1.4.0 and batch jobs
are affected too ([EXP-0069](../06-experiments/EXP-0069-computemesh-1.3.0-campaign.md), "Reported"). Its red `test` and `msrv` checks are
intended (CI finished: exactly those three tests fail on Ubuntu and macOS, all else passes); do not fix, skip or merge anything there. Waiting for others:

- **ComputeMesh's maintainer:** does the code or the document change? (Answered on 2026-12-23: the code.) May `restarts` count a failed start the
  coordinator never heard of?
- **An independent review** of the model, the harness (draft computemesh#36), the tests and the triage.

## Earlier (2026-12-22, ADR-0065 C3e done: the 1.3.0 campaign is recorded)

[EXP-0069](../06-experiments/EXP-0069-computemesh-1.3.0-campaign.md) records the 460 real runs of the released
ComputeMesh 1.3.0: no discrepancy, the same verdicts on Linux and macOS. That ends ADR-0065. Waiting for the owner:

- **Whether to report C1-1.** It is kind 4: ComputeMesh documents that a stop whose commit failed does not survive a
  restart, and in 20 of 20 runs it did. The failing ComputeMesh test and the CodeProof rule are not drafted, because
  that repository is public. The counterexample is saved in `docs/06-experiments/data/exp-0069/c1-1/`.
- **Whether `restarts` may count** a failed start the coordinator never heard of.
- **An independent review** of the model, the harness (draft computemesh#36) and the triage.

After that the directive's Phase 2 comes next (a reusable target adapter and campaign format), with an ADR first.

## Earlier (2026-12-22, ADR-0065 C3d done: 230 macOS runs)

The same 230 runs on the owner's Mac, at the same harness commit: all completed, with the same verdicts as Linux
([ADR-0065](../05-decisions/0065-computemesh-1.3.0-service-campaign.md), "C3d as run"). The observations and comparisons
are in `docs/06-experiments/data/exp-0069/macos/` (commit `b4e2ee0`); the raw bundles are only on the Mac, in
`computemesh/v130-macos`. Next is C3e.

## Earlier (2026-12-22, ADR-0065 C3c done: 230 Linux runs)

Ten Linux runs of each of the 23 scenarios completed at harness commit `4aeee34` (run 51143115769, bundles until
2027-03-22): no run inconclusive, no discrepancy, 30 predicted failures reproduced, ten of them C1-1
([ADR-0065](../05-decisions/0065-computemesh-1.3.0-service-campaign.md), "C3c as run"). Next is C3d on the owner's Mac.

## Earlier (2026-12-22, ADR-0065 C3b done: the harness for ComputeMesh 1.3.0)

The harness is draft pull request [computemesh#36](https://github.com/Marioiubas/computemesh/pull/36), from
`candidate/1.3.0`: 23 scenarios on the published release, judges in a file of their own, 42 tests. Each scenario ran once
here and once in CI. No CI verdict is a discrepancy. The one found in the first trial was an error in the s1
judge, now fixed and recorded in [ADR-0065](../05-decisions/0065-computemesh-1.3.0-service-campaign.md) ("C3b as built").
C1-1 happened in both trials, as predicted. Next is C3c, if the owner says so: ten runs each on Linux, by a commit with
the trailers `Differential-Runs: 10` and `Differential-Milestone: true`. Then C3d (the owner's Mac) and C3e. The ComputeMesh
repository is public, so its pull request states the predictions but not the C1-1 result.

## Earlier (2026-12-22, ADR-0065 accepted, C3a done: predictions for ComputeMesh 1.3.0)

The owner accepted [ADR-0065](../05-decisions/0065-computemesh-1.3.0-service-campaign.md) with all five recommended
answers. C3a is built: the name `computemesh-1.3.0` (`95f7339`), a held disk in the model, and 23 service
scenarios in `rust/differential/1.3.0/`. Their predictions are committed before any real run
([EXP-0068](../06-experiments/EXP-0068-computemesh-1.3.0-predictions.md)). s1 is predicted to fail in one, the
scenario for finding C1-1. Next is C3b: the harness, as a new draft pull request in ComputeMesh from
`candidate/1.3.0`. It must read the failed commit of `replica-unhealthy-commit-held` from the log, because
the prediction is the same without it.

## Earlier (2026-12-22, ADR-0065 proposed: real runs on ComputeMesh 1.3.0)

[ADR-0065](../05-decisions/0065-computemesh-1.3.0-service-campaign.md) proposes C3: s1 to s6 on the released
1.3.0 (`95f7339`), with a new pin, a held disk in the model, 23 service scenarios and a new draft harness in
ComputeMesh. It waits for the owner's answers to five questions; nothing is built or run. Checking it changed two views:
the one-tick race of `replica-coordinator-restart` comes from the model's network delay and should not occur in real
runs, so no sweep is recommended; and C1-1 needs only a running replica, not a held start.

## Earlier (2026-12-22, ADR-0064 C2 done: predictions for s1 to s6)

Ten service scenarios are in `rust/differential/rc9-m2/`, and 22 predictions under
`computemesh-1.3.0-rc.9+m2` are committed before any real run
([EXP-0067](../06-experiments/EXP-0067-computemesh-rc9-m2-predictions.md)). No service check fails. A test
reproduces them byte for byte, so the new name's rules are now fixed. `replica-coordinator-restart` sits on a
one-tick race (`restarts` 2 or 4). ADR-0064 has nothing left to build in Chronos: C3, real runs, needs its own ADR.
ComputeMesh 1.3.0 was released on 2026-12-22 (tag `v1.3.0`, `95f7339`), so the revision it waited for now exists. From
rc.9 to 1.3.0 the scheduler changed only how ready replicas are counted for display (`git diff`, read, not run). The owner still has to decide whether to report C1-1.

## Earlier (2026-12-22, ADR-0064 C1 done: s1 to s6 for rc.9)

[ADR-0064](../05-decisions/0064-computemesh-rc9-service-checks.md) is accepted and C1 is built:
`computemesh-1.3.0-rc.9+m2` runs rc.9 with s1 to s6 and `s3c`. Every earlier name is unchanged (718 of 718
baseline outputs). Random scenarios found five more checker errors and a wrong default, all corrected under the new
name. They also found C1-1, a possible ComputeMesh defect: a stop that failed to commit can leave a replica stopped for
good after a restart. That is simulated and read in the source, not run. Next: C2 (scenarios, predictions,
EXP-0067). C3, real runs, needs 1.3.0 final frozen and a new ADR.

## Earlier (2026-12-22, ADR-0063 done: one ComputeMesh model)

The rc.9 branch is merged. `rust/src/computemesh/` has one model for 1.2.1 to rc.9;
`version.rs` holds the names and the rule table. All 718 baseline outputs match byte for byte,
and random scenarios gave the same files from the old and merged builds
([EXP-0066](../06-experiments/EXP-0066-one-model-same-outputs.md)). The other line's ADR-0054 and
ADR-0055 are now 0060 and 0061; scenario files keep the old numbers. U4 is done too: EXP-0064's
14 pairs are tests (`rust/tests/model_pairs.rs`). Still open: an independent review of the rc.9 model and harness, the Windows
concern, and an ADR to give rc.9 the checks s1 to s6.

## Earlier (2026-12-22, ADR-0063 accepted, U1 done)

[ADR-0063](../05-decisions/0063-one-computemesh-services-model.md) proposes one ComputeMesh services
model for rc.3 to rc.9: a table of version rules, and a baseline of every recorded prediction that the
merged build must reproduce byte for byte. The owner accepted it with the recommended answers.
U1 is done ([EXP-0065](../06-experiments/EXP-0065-baseline-before-the-merge.md)): `rust/tests/baseline.rs`
checks 710 outputs; its test for the other line stays ignored until U2. No model code has changed.
[EXP-0064](../06-experiments/EXP-0064-two-services-models-compared.md): the two models agree in all 14
service scenarios both can express, apart from what `restarts` counts. Next: U2, the merge.

## Earlier (2026-12-22, rc.9 on its own branch; campaign done)

The owner chose "Branch from other line": the rc.9 model is on
`claude/computemesh-1.3.0-rc.9-campaign` (from `0192178`), with ADR-0062 and EXP-0063
there, and this branch stays the rc.3 record. ComputeMesh draft PR
Marioiubas/computemesh#32 ran 19 scenarios ten times each on Linux and on macOS, with
identical results: `s3c-restart-bound` passed in all 240 service runs, the 20 discrepancies are the known kind 2 harness error,
and no real defect was found. Open: an independent review, one ADR to unify the two services models, and the Windows concern.

## Earlier (2026-12-21, ADR-0059 accepted; G1 done, G2 stopped)

ADR-0059 was accepted as drafted.
[EXP-0062](../06-experiments/EXP-0062-computemesh-rc4-rc7-independent-check.md): on the owner's Mac,
all 57 of the earlier sessions' rc.4–rc.7 predictions and differentials were reproduced byte for byte from
their scenarios and recorded observations. Only a provenance header in 26 rc.4/rc.5 CSVs differs (dirty
tree, same source hash). G2 was tried as a merge and aborted: both lines built their own services model,
so integration needs the owner's choice. The Windows diagnostic ran on draft PR Marioiubas/computemesh#30
(13 jobs): 390 trials clean, and the one failure caught was a stale heartbeat file with no live writer, so the
evidence points to the test's timing, not cleanup (EXP-0061). It stays an open acceptance concern until decided.

## Earlier (2026-12-21, the owner's decisions on the open questions)

The owner decided: reconcile D-1/D-2 against rc.9; keep the rc.4 pin as historical
regression evidence and extend the campaign to rc.9; investigate the Windows failure
independently and keep it an open acceptance concern; update #17's description after.

- [EXP-0061](../06-experiments/EXP-0061-computemesh-rc9-reconciliation-and-windows.md),
  a reading with no ComputeMesh run:
  - rc.9 (`e4a7c96`) has rc.7's behaviour; rc.8 and rc.9 change docs and comments only.
  - D-1 and D-2 are resolved on rc.9 by reading. rc.9 documents a two-level upper bound
    on `restarts` (one ahead per replica waiting to start again).
  - Windows: on the current test file, 3 of 29 `windows-build` jobs failed, always case 1
    (`hb-check-exited` survived). Test timing and a real cleanup fault are not yet
    separated. A test-only diagnostic is proposed and needs authorization.
- [ADR-0059](../05-decisions/0059-computemesh-1.3.0-rc.9-campaign.md) (proposed) plans rc.9:
  - build on the rc.4–rc.7 models that other sessions made on
    `proposed/computemesh-1.3.0-rc.5-differential` (Chronos draft PR #4);
  - verify that stack first (its `cargo test --release` passes here; its predictions
    and runs are reported by previous agents, not checked);
  - renumber its colliding ADR-0054 and ADR-0055 on integration;
  - add an rc.9 pin, a two-level check `s3c-restart-bound`, gap scenarios, and a new
    harness draft PR. Four questions wait for the owner.

## Earlier (2026-12-20, ADR-0053 accepted)

The owner accepted [ADR-0053](../05-decisions/0053-computemesh-1.3-differential-campaign.md)
and its answers to Q1–Q5 (the section "The owner's decision"): the 1.3 harness goes
in a separate draft ComputeMesh pull request; checksummed release binaries when
they exist, otherwise a recorded locked build of the exact revision; documentation
divergences are reported at once as preliminary findings; Linux CI and isolated
cloud sessions are allowed; CI artifacts are kept 30 days by default and 90 days
for milestone and release runs. The proposal branch was merged into the
development branch unchanged.

[EXP-0052](../06-experiments/EXP-0052-computemesh-1.3-preliminary-findings.md)
reports D-1 and D-2 as preliminary findings: on rc.3 both are documentation
divergences (one spot-check run, Linux, locked build); on rc.4 every restart is
counted.

**E1 is done** ([EXP-0053](../06-experiments/EXP-0053-computemesh-1.3-rc3-pin.md)):
`computemesh-1.3.0-rc.3` shares the batch rules after a recorded re-read, and its
predictions name `101532e`.

**E2 is done on Linux** ([EXP-0054](../06-experiments/EXP-0054-computemesh-1.3-harness.md)):
the harness reads `computemesh.cli/v1` on draft pull request Marioiubas/computemesh#17
(`5e241f1`), which this session watches; one run per scenario names `101532e`. Its
`test (macos-latest)` failure is a `src/` unit test that fails at `101532e` too.

**E3 is done** ([EXP-0055](../06-experiments/EXP-0055-computemesh-exit-code-not-modelled.md)):
`chronos-observation/2` adds `exit_codes` and `harness_only`, and `compare` answers them
with an `exit-code` property and `not_modelled` in `chronos-differential/2`. `/1`
outputs are unchanged byte for byte.

**E4 is done** ([EXP-0056](../06-experiments/EXP-0056-computemesh-1.3-services-model.md)):
the rc.3 model runs services, and `service_check.rs` tests s1–s6 and s8 in runs that have
one. The seven §4.4 scenarios are in `rust/differential/1.3.0-rc.3/`. Batch outputs are
byte-identical.

**E5 is done on Linux** ([EXP-0057](../06-experiments/EXP-0057-computemesh-1.3-campaign.md)):
harness `9b1ad88` on draft pull request Marioiubas/computemesh#17 (services, `/2`, a 14-job
CI matrix with 90-day milestone artifacts). Ten runs per scenario in this container and in
CI gave identical verdicts. Two discrepancy sets wait for E6: the cancel/kill race and an
s1 exercise-condition mismatch on the coordinator restart. `verify-evidence` now accepts
`chronos-differential/2`. **macOS done** on the owner's Mac (harness `ab4f82b`, a `ps`
process table); it adds s7 on stale-report and service-stop end timing for E6.

**E6 is done** ([EXP-0058](../06-experiments/EXP-0058-computemesh-1.3-triage.md),
`data/exp-0058/triage.csv`): harness `892c6ef`, `371794f` and `4dee6b2` on #17.
- E6-1, the cancel/kill race: kind 3. **Closed** under
  [ADR-0055](../05-decisions/0055-computemesh-cancel-kill-sweep.md) (accepted on "Build
  ADR-0055"), Chronos `395645d`:
  - `chronos-sweep/1` files and `predict ... sweep=FILE` (a `-swept` prediction);
  - E5's 60 h4 and `orphaned_runs` rows now agree;
  - the guard `cancel-then-late-worker-kill` (#17 `9be5d75`) agrees in 10 local and 10 CI runs
    ([EXP-0060](../06-experiments/EXP-0060-computemesh-cancel-kill-sweep.md)).
  - #17's `windows-build` is red. The cause is ComputeMesh's own
    `health_check_processes_do_not_outlive_their_check`, which is intermittent and was also red at the
    pin. Porting `rc/1.3`'s test fix (`b5794ea`) didn't cure it. One re-run passed, so the head is green
    (23 of 23). It is reported on #17 and left for the owner, with `src/` kept at the pin.
- E6-2, coordinator-restart s1: kind 1, model error. **Fixed** under
  [ADR-0054](../05-decisions/0054-computemesh-rc3-model-revision-2.md) (accepted on
  "Build ADR-0054"), at Chronos `8694d2c`:
  - a model `computemesh-1.3.0-rc.3+m2`, whose s1 also judges restarts;
  - `predict ... model=NAME`;
  - an `expect=exercised` contract mode.

  [EXP-0059](../06-experiments/EXP-0059-computemesh-rc3-m2.md): the 30 E5 rows now agree,
  nothing else changed, and the contract is met. ADR-0054's question 3 is done.
  Harness `d54a11d` on #17 counts s1 as exercised only by a replica that ended, one
  placed again, or a coordinator restart. CI passes 22 of 22. All seven service
  scenarios agree with m2, locally and in CI.
- E6-3, service-stop timing: kind 2, fixed.
- E6-4, s7 on macOS under load: kind 2, a harness error. The identity was taken
  late, and reused pids, mostly replica `sleep`s, counted as check children. Fixed
  in `4dee6b2`: macOS passes 10 of 10. The standalone `tests/check_tree.rs` is on #17.
- E6-5, the wrapper kill: documented behaviour.
- D-1 and D-2: kind 5, for the owner.

- The pin stays 1.3.0-rc.3 (`101532e`). rc.4 (`98e8036`) exists, unreviewed: it
  adds `97c4198`, which counts every replica restart (D-1, D-2). Pinning it is the
  owner's call.
- Campaign pins are research pins, separate from Alpha 001 and from every
  acceptance or release pin.

## Earlier (2026-12-20, the proposal for ComputeMesh 1.3.0-rc.3)

ADR-0053 was proposed on branch `proposed/computemesh-1.3-differential` as a
draft pull request, waiting on the owner's five questions.

- Two batch scenarios (`worker-loss-bound`, `cancel-then-worker-kill`) and a test
  are on the branch, on the existing `computemesh-1.2.1` model.
- A one-off spot-check of the rc.2 binary suggests a documentation divergence
  (D-1): service `restarts` does not count restarts after a worker loss or a
  coordinator restart. Reported, not fixed.
- No ComputeMesh branch, tag or `candidate/*` ref was changed.

## Other line (2026-12-22, ComputeMesh 1.3.0-rc.9 model: ADR-0062)

[ADR-0062](../05-decisions/0062-computemesh-1.3.0-rc.9-model.md), on the new
branch `claude/computemesh-1.3.0-rc.9-campaign` (from `0192178`; the owner's
choice), adds the pin `computemesh-1.3.0-rc.9` (`e4a7c96`): rc.7's code under new
documentation. `s3c-restart-bound` judges rc.9's two-level bound per replica, for
a stopped or waiting service too. `rust/differential/rc9/` is rc.7's files renamed
plus three. Every earlier prediction is byte-identical. Its
campaign ([EXP-0063](../06-experiments/EXP-0063-computemesh-1.3.0-rc.9-campaign.md),
ComputeMesh draft pull request #32) completed 190 of 190 runs on Linux and 190 of
190 on macOS, with identical results: `s3c` passed in all 240 service runs, and the only
discrepancies are the known kind 2 harness error. Next: an independent review of the
model and harness, and one ADR to unify the two services models.
The branch `claude/blissful-gates-63nq3i` holds ADR-0058, ADR-0059 and EXP-0061 and
EXP-0062; one later ADR would unify the two models.

## Other line (2026-12-20, ComputeMesh 1.3.0-rc.7 model: ADR-0057)

[ADR-0057](../05-decisions/0057-computemesh-1.3.0-rc.7-model.md), new commits on
the same branch (draft PR #4), adds the pin `computemesh-1.3.0-rc.7`
(`aceac04`, frozen as `candidate/1.3.0-rc.7`): rc.6 plus the CM13-06 fix, where
a service replica attempt whose process never started (`TaskResult.started:
false`) counts no restart but still backs off. The model gains `started` on
`TaskDone` (printed only when false) and the cluster key `start_fails_until`.
`rust/differential/rc7/` is `rc6/` renamed plus `service-start-fails` (matched
to the rc.7 harness: workspaces read-only until tick 85): 4 tries fail before
start, the fifth runs; rc.7 predicts `service_restarts` 0 and `s3b` holds,
while rc.6's counting gives 4 and fails it. k is the dispatches lost before
start, so an answered pre-start failure is not in it (§3, a reading the owner
can overrule). rc.4–rc.6 outputs are byte-identical. Compared with 42 real
macOS rc.7 runs (§9): `service-start-fails` agrees 3/3 (4 tries fail, restarts
0, `s3b` holds), and every other verdict is as on rc.6. Next: Linux runs, and
the owner's confirmation of §3.

## Other line (2026-12-20, ComputeMesh 1.3.0-rc.6 model: ADR-0056)

[ADR-0056](../05-decisions/0056-computemesh-1.3.0-rc.6-model.md), new commits on
the same branch (`proposed/computemesh-1.3.0-rc.5-differential`, draft PR #4),
adds the pin `computemesh-1.3.0-rc.6` (`f5f01e2`, frozen as `candidate/1.3.0-rc.6`):
rc.5 plus the CM13-05 fix, where a worker lost before a held replica's `Assign`
was sent counts no restart. `rust/differential/rc6/` is `rc5/` with the model
renamed. Predicted: only `service-worker-kill-while-committing` changes
(restarts 0, `s3b` holds); rc.4 and rc.5 outputs are byte-identical. The pin
first named the unfrozen `42901c7`; it was updated in place to the frozen
commit (ADR-0056 §1a). Compared with 39 real macOS rc.6 runs (ADR-0056 §9):
the CM13-05 scenario now agrees 3/3 (restarts 0, `s3b` holds), and every other
verdict is as on rc.5. Next: Linux runs.

## Other line (2026-12-20, ComputeMesh 1.3.0-rc.5 model: ADR-0061)

[ADR-0061](../05-decisions/0061-computemesh-1.3.0-rc.5-model.md), on branch
`proposed/computemesh-1.3.0-rc.5-differential` (stacked on the rc.4 branch),
covers the rc.5 model:

- **The pin.** `computemesh-1.3.0-rc.5` models rc.5's held dispatch: the
  `Assign` is sent only after the start record commits, and an unsent dispatch
  is undone.
- **The oracle.** The owner's bound is the check `s3b-restart-bound`. rc.4
  keeps `s3`.
- **The predictions.** CM13-04 now holds. A worker killed after the commit and
  before the start is the allowed overcount (k = 1). A worker killed while the
  start record commits fails the bound: rc.5's `remove_worker` counts a loss
  for a replica that never ran.
- **Next.** Real runs need an rc.5 harness, which the owner must approve.

## Other line (2026-12-20, ComputeMesh 1.3.0-rc.4: ADR-0060, F1 and F2 done)

The owner's review held rc.4 (`0ed3df1`) and asked for an rc.4 campaign.
[ADR-0060](../05-decisions/0060-computemesh-1.3.0-rc.4-differential-campaign.md)
plans it on branch `proposed/computemesh-1.3.0-rc.4-differential`, which is
stacked on ADR-0053's branch.

- **F1 is done.** The pin `computemesh-1.3.0-rc.4` sits beside the kept 1.2.1
  and rc.3 pins, and `rust/differential/rc4/` holds the batch scenarios. The
  batch predictions are the same bytes as under 1.2.1.
- **The contract.** `s3-restart-accounting` is read from rc.4's docs: an
  equality. CM13-04 is predicted to break it. #18's allowed overcount also
  breaks it, which needs the owner's decision.
- **F2 is done.** The rc.4 model has services: the scenarios
  `rust/differential/rc4/service-*.json` and the check `s3-restart-accounting`.
  CM13-04 is predicted to fail it in 20 of 20 runs (2 starts, 0 restarts); the
  after-commit control holds.
- **Next.** F3 is the harness, a separate ComputeMesh draft pull request,
  raised as a proposal card. F4 is E3.

## Previous (2026-12-20, D5)

[ADR-0052](../05-decisions/0052-computemesh-real-system-differential.md), real-system
differential verification against ComputeMesh `v1.2.1`, is accepted.

- **D1** is built in Chronos: `predict` and `compare`.
- **D2** is built in ComputeMesh, as the owner chose ("Draft PR in ComputeMesh"):
  `tests/differential/` on branch `claude/differential-harness` (`ecc1350`), the
  draft pull request Marioiubas/computemesh#16. This session watches it. It is
  never merged by an agent.
- **Assumptions, recorded in the ADR.** Q2 (building and running ComputeMesh
  here) was taken as implied, and Q3 as `v1.2.1`. Q4 and Q5 are open.

[EXP-0048](../06-experiments/EXP-0048-computemesh-differential-smoke.md) has one real
run per area, as implementation tests on one host:

- two scenarios agree;
- worker-kill reproduces H4;
- stale-partition has 3 count discrepancies, placement nondeterminism on a
  preliminary reading.

**D3 is done.** [EXP-0049](../06-experiments/EXP-0049-computemesh-cancel-and-worker-loss.md)
has ten runs each of `cancel-running`, `worker-kill` and the new `worker-stop`
(SIGSTOP and SIGCONT, which the model treats as a partition). It found no
discrepancy in the 30 runs, and H4 was reproduced 10/10. The harness is at
`d32a620` in the draft pull request.

**D4 is done.** [EXP-0050](../06-experiments/EXP-0050-computemesh-stale-leases-and-publication.md)
has ten runs each:

- **publish-restart:** all 10 agree.
- **stale-partition:** the count discrepancies recurred. They trace to the
  harness's worker join race: both schedulers break ties by the lowest worker
  id. Harness `3114ac3` makes workers join in order, and a control of ten runs
  agreed on every count. It is a harness error, kind 2.

**D5 is done, and so is ADR-0052's campaign.**
[EXP-0051](../06-experiments/EXP-0051-computemesh-differential-summary.md):

- **Triage.** Every discrepancy is a harness error (kind 2). None is a model
  error or a ComputeMesh defect, so no regression contract was drafted.
- **Confirmation.** At the final harness, `3114ac3`, five scenarios × 10 runs
  gave 550 agree, 10 reproduced and 0 discrepancies.
- **Q4 and Q5, answered by the owner.**
  - Regression contracts get independent review: Chronos, the repository's
    maintainer, CodeProof, and the owner. A draft pull request may carry a
    failing test under strict rules.
  - The harness's CI keeps an artifact bundle on success and failure. This is
    implemented in `cfa120d` on the draft pull request
    Marioiubas/computemesh#16, which stays a draft.

No further milestone is planned. The next step is the owner's. The
IntelligenceOS draft pull request Marioiubas/intelligenceos#12 stays a draft at
`b910b30`.

## Current state (2026-11-17)

**v0.1 through v1.29 are complete. In progress: a parallel Rust port**
([ADR-0041](../05-decisions/0041-rust-port.md)) in `rust/`, std only, each
command checked byte for byte against the Java fixtures (`cargo test --release`
in `rust/`); R1, the engine, R2, the network and `flood`, R3, the Raft
core and `raft`, R4, `replicate`, `partition`, and `stale-leader`, R5,
PreVote and CheckQuorum, R6, clients on the network and `client`, R7, reads
at the leader and `stale-read`, R8, leadership transfer and `handover`, R9,
snapshots and `catch-up`, R10, membership changes and `membership`, R11,
client features, `pipeline`, and `readers`, R12, session expiry and
`sessions`, R13, lease reads and `drift`, R14, one probe round for many
reads and `batchreads=on`, R15, FIFO client order and `fifo=on`, R16,
sessions continued with `retried=on` and `maxsessions=N`, R17, catching
up ahead and joint consensus with `add-ahead`, `replace`, and
`replace-joint`, R18, transfers to an automatic target with `handover
auto`, `down-target`, and `down-auto`, and R19, message sizes and chunked
snapshots with `wide=on`, `bandwidth=B`, `chunk=C`, and `anchor=on`,
R20, serializable reads with `readers serializable`, R21, reads that
follow what a client has seen with `read-back` and `seen=on`, and R22,
disk faults with `power-loss`, `disk=`, `persist=`, and `torn=`, are done
([R3 journal](../07-journal/2026-12-14-r3-rust-raft.md),
[R4 journal](../07-journal/2026-12-14-r4-rust-replication.md),
[R5 journal](../07-journal/2026-12-14-r5-rust-prevote-checkquorum.md),
[R6 journal](../07-journal/2026-12-14-r6-rust-clients.md),
[R7 journal](../07-journal/2026-12-14-r7-rust-reads.md),
[R8 journal](../07-journal/2026-12-14-r8-rust-transfer.md),
[R9 journal](../07-journal/2026-12-14-r9-rust-snapshots.md),
[R10 journal](../07-journal/2026-12-15-r10-rust-membership.md),
[R11 journal](../07-journal/2026-12-15-r11-rust-client-features.md),
[R12 journal](../07-journal/2026-12-15-r12-rust-session-expiry.md),
[R13 journal](../07-journal/2026-12-16-r13-rust-lease-reads.md),
[R14 journal](../07-journal/2026-12-17-r14-rust-batched-reads.md),
[R15 journal](../07-journal/2026-12-17-r15-rust-fifo-order.md),
[R16 journal](../07-journal/2026-12-17-r16-rust-sessions-continued.md),
[R17 journal](../07-journal/2026-12-17-r17-rust-joint-consensus.md),
[R18 journal](../07-journal/2026-12-17-r18-rust-automatic-transfer.md),
[R19 journal](../07-journal/2026-12-17-r19-rust-chunked-snapshots.md),
[R20 journal](../07-journal/2026-12-17-r20-rust-serializable-reads.md),
[R21 journal](../07-journal/2026-12-17-r21-rust-reads-that-follow-what-a-client-has-seen.md),
[R22 journal](../07-journal/2026-12-17-r22-rust-disk-faults.md),
[R23 journal](../07-journal/2026-12-17-r23-rust-experiment-runner.md),
[R24 journal](../07-journal/2026-12-17-r24-rust-lab-scripts.md),
[R25 journal](../07-journal/2026-12-17-r25-rust-time-axis.md),
[R26 journal](../07-journal/2026-12-18-r26-rust-charts-and-provenance.md),
[R27 journal](../07-journal/2026-12-18-r27-rust-run-files.md),
[R28 journal](../07-journal/2026-12-19-r28-rust-render-and-lab.md)); every
demo and demo option runs in Rust, and so do `experiment` and `timeline`
(plans with lab scripts included), `script`, `axis`, `axis-check`, and
`report`. R26 ([ADR-0042](../05-decisions/0042-rust-charts-and-provenance.md))
draws charts with the standard library (not Java's PNG bytes), embeds build
provenance from `build.rs`, and writes a verifiable evidence manifest beside
each report (`verify-evidence`, `charts`, `provenance`); all 47 committed
datasets are reproduced below their first line
([parity report](../06-experiments/rust-parity-report.md)). R27
([ADR-0043](../05-decisions/0043-rust-run-files.md)) ports `record`, `replay`,
and `replay-check`: Java's `chronos-run/1` format unchanged, a Rust file
differing from Java's only in its provenance line and seal, and each build
replaying the other's files. R28
([ADR-0044](../05-decisions/0044-rust-render-and-terminal-lab.md)) ports the
window's controller whole, `render` with the port's own pixels, and `lab` as
a terminal laboratory of typed commands that needs no display; no Java
command is left unported. The IntelligenceOS work began with I1
([ADR-0045](../05-decisions/0045-intelligenceos-reliability-engine.md),
[I1 journal](../07-journal/2026-12-19-i1-intelligenceos-integration-plan.md)).
It added the root `CHRONOS_STARTUP_INTEGRATION.md`, the
[parity verification report](../06-experiments/rust-parity-verification.md)
(87 of Java's packaged-demo checks and 47 datasets on the Rust build, through
the new `rust/tests/jdk/ParitySweep.java`), and a source reading of
[ComputeMesh 1.2.1](../02-architecture/computemesh-1.2.1-protocol.md).
ComputeMesh and CodeProof are cloned read-only under `/home/user/marioiubas/`;
a fresh container needs them cloned again. I2
([ADR-0046](../05-decisions/0046-scenario-interface-and-reports.md),
[I2 journal](../07-journal/2026-12-20-i2-scenario-interface-and-reports.md))
added the `scenario` module and `scenario FILE DIR`: a `chronos-scenario/1`
JSON file runs one Raft run and writes its run file, `chronos-trace-json/1`
lines, a `chronos-invariants/1` report, and a manifest `verify-evidence`
checks; examples are in `rust/scenarios/`. I3
([ADR-0047](../05-decisions/0047-computemesh-model.md),
[EXP-0044](../06-experiments/EXP-0044-computemesh-model.md),
[I3 journal](../07-journal/2026-12-20-i3-computemesh-model.md)) added
`rust/src/computemesh/`: a scenario file with `"model": "computemesh-1.2.1"`
runs a model of ComputeMesh 1.2.1 under faults, with 11 invariants that decide
the exit status and hypotheses H1–H4 that are only reported. I4
([ADR-0048](../05-decisions/0048-codeproof-acceptance-reports.md),
[EXP-0045](../06-experiments/EXP-0045-codeproof-acceptance.md),
[I4 journal](../07-journal/2026-12-20-i4-codeproof-acceptance.md)) added
`rust/src/acceptance/` and three commands: `accept MANIFEST|DIR OUT [at=TIME]`
writes CodeProof acceptance reports `1.0.0` (unsealed, `observed`, never
`formal`); `contract MANIFEST DIR expect=fixed|detected [checks=ID,...]` saves a
counterexample as `scenario.json`, `contract.json`, and a CodeProof policy; and
`contract-check DIR OUT [at=TIME]` reruns it and writes a contract report the
policy gates on (exit 0 met, 1 not met, 2 refused). CodeProof is built in the
scratchpad only (`cargo build --release --locked` into a scratch target); it is
not a dependency. I5
([ADR-0049](../05-decisions/0049-fault-exploration-and-minimization.md),
[EXP-0046](../06-experiments/EXP-0046-fault-benchmarks.md),
[I5 journal](../07-journal/2026-12-20-i5-fault-exploration.md)) added
`rust/src/exploration/` and two commands: `explore SPACE DIR` runs every point
of a `chronos-space/1` file and writes runs and cells tables, the kept found
runs as scenario files, and a bundle; `minimize SCENARIO DIR [check=ID]`
shrinks a failing scenario (same seed, budget 2,000 runs) and writes the
minimized scenario, its steps, and its `scenario` bundle, ready for `contract`.
The fault benchmark suite is `rust/benchmarks/` with committed results; the
test `the_committed_benchmark_results_are_reproduced` explores it again, so a
model change shows as a diff there. I6
([ADR-0050](../05-decisions/0050-reliability-studio-and-envelopes.md),
[EXP-0047](../06-experiments/EXP-0047-intelligenceos-envelopes.md),
[I6 journal](../07-journal/2026-12-20-i6-reliability-studio.md)) inspected
IntelligenceOS read-only at `cc06e28` (cloned to `/home/user/marioiubas/intelligenceos`
in the session) and added `rust/src/envelope/` and `envelope MANIFEST|DIR OUT
[bind=REPO]`, which writes IntelligenceOS evidence envelopes v1 from verified
`scenario`, `explore`, and `minimize` bundles, plus the root
`RELIABILITY_STUDIO_SPEC.md`. `intelos` was built in the scratchpad only, like
CodeProof; it is not a dependency. **ADR-0045's milestones I1–I6 are done.**
The owner answered those questions on 2026-12-20
([ADR-0051](../05-decisions/0051-shared-simulation-evidence-contract.md),
[journal](../07-journal/2026-12-20-intelligenceos-posture-groups.md)). The
envelope's canonical schema is now IntelligenceOS's shared contract
`chronos.simulation-evidence/1` (schema SHA-256 `b1d3ac22…5c27`), and Chronos
keeps no copy. The posture-group correction is the **draft** pull request
Marioiubas/intelligenceos#12 (branch `claude/posture-evidence-groups`). Do not
merge, deploy, or mark it ready. Chronos code is unchanged. The licence stays
rights-reserved, Rust stays std only, and no CI acceptance is claimed until both
jobs run and pass.
CI has a second job, `rust-port`; every recent GitHub run never started because of an account billing block, which the owner
must clear (see the R3 journal). The Java
project is unchanged and authoritative. Java checks need JDK 25 (Temurin); a
fresh container may need it installed again. The owner chose each milestone
after the original roadmap ended at v1.0.
- **v1.29 ready to defend:**
  [ADR-0040](../05-decisions/0040-ready-to-defend.md) and the
  [v1.29 journal](../07-journal/2026-11-17-v1.29-ready-to-defend.md). No new
  behaviour:
  - the [core study path](../03-java-oop/core-study-path.md), 21 items;
  - the [code map](../02-architecture/code-map.md);
  - the [presentation](../10-presentation/presentation-outline.md), one story
    in five results, with the rest as backup slides;
  - the per-milestone history moved out of the status note.

  An independent audit corrected four false claims in the deck. Explain-back
  sessions start when the student asks, one core item at a time; they are
  practice, never recorded as mastery.
- **v1.28 replayable runs from files:**
  [ADR-0039](../05-decisions/0039-replayable-runs-from-files.md),
  [EXP-0043](../06-experiments/EXP-0043-replayable-runs.md) (pre-registered at
  `e5eea6e` and run: H1–H4, C1, and C2 supported), and the
  [v1.28 journal](../07-journal/2026-11-10-v1.28-run-files.md). Its first
  commit corrected the laboratory toolbar's hidden last button (found in
  v1.27). EXP-0043 ran last, after every experiment registered before it.
- **v1.27 disks and lost writes:**
  [ADR-0038](../05-decisions/0038-disks-and-lost-writes.md),
  [EXP-0042](../06-experiments/EXP-0042-disks-and-lost-writes.md) (pre-registered
  at `54bb9ce` and run: H0–H4 and H6 supported, H5 not), and the
  [v1.27 journal](../07-journal/2026-11-04-v1.27-disk-faults.md).
- **v1.26 a time axis in the laboratory:**
  [ADR-0037](../05-decisions/0037-time-axis-in-the-laboratory.md),
  [EXP-0041](../06-experiments/EXP-0041-time-axis.md) (pre-registered at
  `3440a48` and run: H0–H3 supported), and the
  [v1.26 journal](../07-journal/2026-11-04-v1.26-time-axis.md).
- **v1.25 reads that follow what a client has seen:**
  [ADR-0036](../05-decisions/0036-reads-that-follow-what-a-client-has-seen.md),
  [EXP-0040](../06-experiments/EXP-0040-reads-that-follow-what-a-client-has-seen.md)
  (pre-registered at `201029a` and run: H0–H8 supported), and the
  [v1.25 journal](../07-journal/2026-11-03-v1.25-read-back.md).
- **v1.24 servers in regions, and serializable reads:**
  [ADR-0035](../05-decisions/0035-servers-in-regions.md),
  [EXP-0039](../06-experiments/EXP-0039-servers-in-regions.md) (pre-registered
  at `068e1f0` and run: HA0–HA3 and HB0–HB10 supported), and the
  [v1.24 journal](../07-journal/2026-10-27-v1.24-regions.md).
- **v1.23 message sizes and chunked snapshots:**
  [ADR-0034](../05-decisions/0034-message-sizes-and-chunked-snapshots.md),
  [EXP-0038](../06-experiments/EXP-0038-message-sizes-and-chunked-snapshots.md)
  (pre-registered at `79c874c` and run: HA0–HA5 and HB0–HB7 supported), and
  the [v1.23 journal](../07-journal/2026-10-27-v1.23-message-sizes.md).
- **v1.22 transfers to an automatic target:**
  [ADR-0033](../05-decisions/0033-automatic-transfer-target.md),
  [EXP-0037](../06-experiments/EXP-0037-automatic-transfer-target.md)
  (pre-registered at `416d476` and run: H0–H6 supported), and the
  [v1.22 journal](../07-journal/2026-10-27-v1.22-automatic-transfer.md).
- **v1.21 membership, continued:**
  [ADR-0032](../05-decisions/0032-joint-consensus-and-catch-up-ahead.md),
  [EXP-0036](../06-experiments/EXP-0036-catch-up-ahead-and-joint-consensus.md)
  (pre-registered at `9d0eb4b` and run: H0–H8 supported, H9 not), and the
  [v1.21 journal](../07-journal/2026-10-24-v1.21-joint-consensus.md).
- **v1.20 availability with client load:**
  [ADR-0031](../05-decisions/0031-commands-that-commit.md),
  [EXP-0035](../06-experiments/EXP-0035-commands-that-commit.md) (H0–H7
  supported on the held-out seeds), and the
  [v1.20 journal](../07-journal/2026-10-24-v1.20-commands-that-commit.md).
- **v1.19 sessions, continued:**
  [ADR-0030](../05-decisions/0030-sessions-continued.md), the correction of
  ADR-0022's floor for keep-alives before it,
  [EXP-0034](../06-experiments/EXP-0034-sessions-continued.md) (12 of 13
  hypotheses supported; RB3 not), and the
  [v1.19 journal](../07-journal/2026-10-24-v1.19-sessions-continued.md).
- **v1.18 clocks, continued:**
  [ADR-0029](../05-decisions/0029-clocks-continued.md), the correction of
  ADR-0024's voters' rules before it,
  [EXP-0033](../06-experiments/EXP-0033-clocks-continued.md), and the
  [v1.18 journal](../07-journal/2026-10-24-v1.18-clocks-continued.md).
- **v1.17 FIFO client order as an option:**
  [ADR-0028](../05-decisions/0028-fifo-client-order.md),
  [EXP-0032](../06-experiments/EXP-0032-fifo-client-order.md), and the
  [v1.17 journal](../07-journal/2026-10-24-v1.17-fifo-client-order.md).
- **v1.16 one probe round for many reads:**
  [ADR-0027](../05-decisions/0027-one-probe-round-for-many-reads.md),
  [EXP-0031](../06-experiments/EXP-0031-one-round-for-many-reads.md), and the
  [v1.16 journal](../07-journal/2026-10-24-v1.16-one-round-for-many-reads.md).
- **v1.15 membership controls in the laboratory:**
  [ADR-0026](../05-decisions/0026-lab-membership-controls.md),
  [EXP-0030](../06-experiments/EXP-0030-lab-membership-replay.md), and the
  [v1.15 journal](../07-journal/2026-10-23-v1.15-lab-membership.md).
- **v1.14 availability under message loss:**
  [ADR-0025](../05-decisions/0025-confirmed-leader-under-loss.md),
  [EXP-0029](../06-experiments/EXP-0029-confirmed-under-loss.md), and the
  [v1.14 journal](../07-journal/2026-10-23-v1.14-confirmed-leader.md).
- **v1.13 lease-based reads with clocks that drift:**
  [ADR-0024](../05-decisions/0024-lease-reads.md),
  [EXP-0028](../06-experiments/EXP-0028-lease-reads.md), and the
  [v1.13 journal](../07-journal/2026-10-23-v1.13-lease-reads.md).
- **v1.12 session expiry:**
  [ADR-0023](../05-decisions/0023-session-expiry.md),
  [EXP-0027](../06-experiments/EXP-0027-session-expiry.md), and the
  [v1.12 journal](../07-journal/2026-10-22-v1.12-session-expiry.md).
- **v1.11 client features:**
  [ADR-0022](../05-decisions/0022-client-features.md),
  [EXP-0026](../06-experiments/EXP-0026-pipelining-and-follower-reads.md), and the
  [v1.11 journal](../07-journal/2026-10-22-v1.11-client-features.md).
- **v1.10 membership changes:**
  [ADR-0021](../05-decisions/0021-membership-changes.md),
  [EXP-0025](../06-experiments/EXP-0025-membership-changes.md), and the
  [v1.10 journal](../07-journal/2026-10-21-v1.10-membership-changes.md).
- **v1.9 snapshots and log compaction:**
  [ADR-0020](../05-decisions/0020-snapshots-and-log-compaction.md),
  [EXP-0024](../06-experiments/EXP-0024-snapshots-catch-up.md), and the
  [v1.9 journal](../07-journal/2026-10-21-v1.9-snapshots.md).
- **v1.8 leadership transfer:**
  [ADR-0019](../05-decisions/0019-leadership-transfer.md),
  [EXP-0023](../06-experiments/EXP-0023-leadership-transfer.md), and the
  [v1.8 journal](../07-journal/2026-10-21-v1.8-leadership-transfer.md).
- **v1.7 read-only queries with several clients:**
  [ADR-0018](../05-decisions/0018-read-only-queries.md),
  [EXP-0022](../06-experiments/EXP-0022-stale-reads.md), and the
  [v1.7 journal](../07-journal/2026-10-21-v1.7-read-only-queries.md).
- **v1.6 timing beyond the heartbeat ratio (latency in cluster lines):**
  [ADR-0017](../05-decisions/0017-latency-in-cluster-lines.md),
  [EXP-0021](../06-experiments/EXP-0021-window-and-ratios.md), and the
  [v1.6 journal](../07-journal/2026-10-21-v1.6-latency.md).
- **v1.5 client retries with deduplication:**
  [ADR-0016](../05-decisions/0016-client-retries-and-deduplication.md),
  [EXP-0020](../06-experiments/EXP-0020-client-retries.md), and the
  [v1.5 journal](../07-journal/2026-10-21-v1.5-client-retries.md).
- **v1.4 cluster size and Raft timing in plans:**
  [ADR-0015](../05-decisions/0015-cluster-shapes-in-plans.md),
  [EXP-0019](../06-experiments/EXP-0019-timing-and-size.md), and the
  [v1.4 journal](../07-journal/2026-10-21-v1.4-cluster-shapes.md).
- **v1.3 time-series metrics:** [ADR-0014](../05-decisions/0014-time-series-metrics.md),
  [EXP-0017](../06-experiments/EXP-0017-stale-leader-time.md),
  [EXP-0018](../06-experiments/EXP-0018-availability-under-loss.md), and the
  [v1.3 journal](../07-journal/2026-10-21-v1.3-time-series.md).
- **v1.2 opt-in CheckQuorum:** [ADR-0013](../05-decisions/0013-checkquorum.md),
  [EXP-0015](../06-experiments/EXP-0015-checkquorum-stale-leader.md),
  [EXP-0016](../06-experiments/EXP-0016-checkquorum-loss.md), and the
  [v1.2 journal](../07-journal/2026-10-21-v1.2-checkquorum.md).
- **v1.1 opt-in PreVote:** [ADR-0012](../05-decisions/0012-prevote.md),
  [EXP-0013](../06-experiments/EXP-0013-prevote-partition.md), and
  [EXP-0014](../06-experiments/EXP-0014-prevote-loss.md).

See [verification](../01-project/verification.md) for the final revisions and
counts. Earlier: v1.0's experiment runner
([ADR-0011](../05-decisions/0011-experiment-runner.md),
[EXP-0012](../06-experiments/EXP-0012-experiment-runner.md)).

**Standing authorization ([provenance](../01-project/provenance.md)):** progress
through roadmap milestones independently and push the work branch
`claude/blissful-gates-63nq3i`. Each milestone is verified and recorded before the
next. Not authorized: merging to `main`, force-pushing, releases, visibility changes.

**Hosted CI is unavailable** (GitHub account Actions spending-limit block).
Verify in the session.

**Cloud sessions:** the base image has only JDK 21. Fetch Temurin 25 into scratch
space from the Adoptium API, verify its SHA-256, and never commit it.

## Build and verify

```sh
java tools/Chronos.java verify
java -jar build/chronos.jar script src/test/fixtures/lab-session.script
java -jar build/chronos.jar render src/test/fixtures/lab-session.script build/lab.png
java -jar build/chronos.jar report docs/06-experiments/data/exp-0011.plan build/report
```

Committed datasets: regenerate a plan with `experiment PLAN` and compare it with
the dataset (minus the provenance line). Any difference means the simulation
changed since the experiment: re-run the experiment and add a row to its run
history; never edit a dataset by hand. Presentation figures:
[figures](../10-presentation/figures.md).

Other commands:
- the demos `flood`, `raft`, `replicate`, `partition minority-leader|majority-leader`,
  `stale-leader`, `client MODE`, `stale-read MODE`, `handover VARIANT`,
  `catch-up`, `membership VARIANT`, `pipeline WINDOW [fifo=on]`, `readers MODE`,
  `sessions stop|reregister [retried=on] [maxsessions=N]`, and `drift lease|read-index RATE
  [clock=followers]` (with `seed=… jitter=… loss=…`, and for the Raft demos
  `drift=D`, `prevote=on`, `checkquorum=on`, `leasevote=on`, `snapshot=N`,
  `expiry=T`, `lease=B`, and `batchreads=on`), and `ordering`;
- `lab`, which needs a display, with `clients=N reads=MODE window=W` for
  clients, `fifo=on` for their FIFO order, `expiry=T` for clients that
  register, `lease=B` (with `leasevote=on` or `prevote=on`) for lease reads,
  `batchreads=on` for a leader that batches reads, `drift=D` for servers'
  clocks drawn from 1000 ± D, and `maxsessions=N` (with clients and
  `expiry=T`) for a bound on open sessions.

**Checking the real window in a cloud session:** Xvfb is in the base image.

```sh
xvfb-run -a -s "-screen 0 1440x960x24" java -cp build/classes/main tools/LabWalkthrough.java build/walkthrough
```

It saves screenshots, which the `Read` tool can show, and exits non-zero if
parity fails. It also takes `snapshot=N`, `leasevote=on`, `expiry=T`, `batchreads=on`,
`lease=B`, `drift=D`, `maxsessions=N` (with clients and `expiry=T`; without them it
prints its usage and exits 2), and `clients=N reads=MODE window=W fifo=on` after the output
directory; with clients it hands one a write and another a read, with
`expiry=T` too it cuts the first client off for longer than the timeout, with
`lease=B` it shows the leader's lease and halves its clock, and with `fifo=on`
(and a window of at least 2) it loses a client's write so that the next one is
held. Since v1.22 it also asks the leader for an automatic transfer with the
inspector's Transfer (auto). Run it under `timeout 300`; a failed
walkthrough exits with status 1. `render` gives a headless PNG without any display.

Use a full JDK 25 or newer. Refer to [setup](../01-project/setup.md).

## Working method that proved useful

For each milestone:
1. Write the ADR first.
2. Make focused commits: decision, code, tests, notes. Check that each code
   commit is green on its own (a clean worktree helps).
3. Run `verify` on a clean commit.
4. Run a mutation probe of single-edit mutants with a control copy, re-running
   earlier mutants as regression. Add tests for every survivor, and record
   equivalent mutants with a reason. Remove redundant code that an equivalent
   mutant exposes.
5. Check golden masters by hand against the written rules.
6. Run probes from a separate clean `git worktree`, so the working tree can be
   edited while they run (each mutant copies the probed tree).
7. Write an experiment record, a journal entry, and status, then push.
8. For a new experiment, commit and push the plan and hypotheses before the
   first run (pre-registration, as in EXP-0011).
9. Give probe mutants that can stop a scenario's progress a timeout
   (`probe4.sh` in the session's scratch space used `timeout 300`); a hang is a
   detected failure.

## Next step: the owner's choice

After v1.11 the owner chose all six [backlog](backlog.md) candidates, in order
("okay go ahead 1-6 in order"), and all six are complete:
1. ~~session expiry, and client scenarios whose faults come at fixed ticks~~
   (v1.12, done);
2. ~~lease-based reads with clocks that drift~~ (v1.13, done);
3. ~~availability under loss~~ (v1.14, done);
4. ~~membership controls in the laboratory~~ (v1.15, done);
5. ~~one probe round for many reads~~ (v1.16, done);
6. ~~FIFO client order as an option~~ (v1.17, done).

After v1.17 the owner chose all eleven [backlog](backlog.md) candidates, in
order ("okay go ahead with candidates 1-11 in order"): v1.18 to v1.28, each
with its ADR first, which sets its scope, and each finished and verified
before the next. v1.18, clocks continued, v1.19, sessions continued, and
v1.20, availability with client load, v1.21, membership continued, v1.22,
transfers to an automatic target, v1.23, message sizes and chunked
snapshots, v1.24, per-link latency (servers in regions) and serializable
reads, v1.25, reads that follow what a client has seen, and v1.26, a
graphical time axis in the laboratory, v1.27, disk faults, and v1.28,
replayable runs from files, are complete. After them, v1.29, ready to defend
(chosen 2026-11-17, "start"), added no behaviour and prepared the defense. No
milestone is chosen after it: the next is the owner's to choose (each ADR left
candidates in the backlog), with its ADR first.
The owner and
course items
in the backlog (hosted CI, the explain-back, the presentation, the course
rules, a real desktop display, a license) remain.

At the owner's request ("map the plan for v 1.16 and v1.17 … with sub
agents"), subagents planned and audited v1.16 and v1.17, and two builders
will build them in parallel; the lead reviews, fixes, and integrates them in
order, each still with its ADR first, a pre-registered experiment, a probe,
and a gate. The plans live in the session's scratch space, not in the
repository; what reaches the branch is recorded in each milestone's journal.

**Lessons from v1.28 (the lead's):**
- The cloud container restarted four times in about three hours (2026-11-16
  to 17), each time a reboot of the machine. Make every long run
  resumable by its own units: a plan in an experiment's loop, a stage of the
  gate, a mutant of the probe. Keep each unit's finished output, and say in the
  record which attempt produced what.
- A value that repeats a check made elsewhere can turn an earlier mutant into a
  survivor. Compare every result of the regression with the previous probe's,
  not only the survivors you expect. Here that found two equivalent mutants
  and one test gap (`c93a94b`).

**Lessons from v1.26 (the builder's):**
- `refs/stash` is shared by every worktree of the repository: a builder in a
  scratch worktree must not stash (it would move the user's stash). To commit
  one step while the next is half written, verify an export of the index
  instead.
- A layout test of the packed window must compare runs at the same tick: a
  fresh session at t=0 has no event lines, so the event log has no horizontal
  scroll bar and the window is 15 pixels shorter than a moment later.
- A named class extending a Swing component trips `-Xlint:serial`; the v0.5
  answer (an anonymous subclass owned by a plain class) also covers a scroll
  pane that caps its own height, so no `@SuppressWarnings` was needed.
- An audit's "drive the real controller" fix cost nothing measurable here:
  `axis-check` took about as long with a `LabController` per return point as
  with the session calls, because stepping the run tick by tick dominates.

**Lessons from v1.25 (the builder's):**
- A record that gains an optional component keeps every trace unchanged only if
  its `toString` is written by hand (a generated one prints every component);
  `OptionalLong` tells "does not track" from "tracks, and has seen 0".
- Tests asked for by an audit can be derived from scripted messages before the
  first run, exactly as the plan's own: the four added here (a read lost with a
  crash, a duplicate's index, keep-alives carrying `seen`, a read judged by the
  attempt answered) all passed on their first run with the hand-derived lines.
- Building the base and the new jar from `git archive` exports gives byte-equal
  jars to the planner's and auditor's, so their development tables can be
  compared below the provenance line without trusting anyone's build.

**Lessons from v1.24 (the builder's):**
- When v1.24's prototype was written on v1.22 and built on v1.23, the clean
  hunks went in with `git apply` and the 29 conflicting ones by hand; the quiet
  hazard was a wither that rebuilt a record with an older, shorter
  constructor. A test that passes a value through every wither catches it.
- A test comment that says when something happens must be read off the trace:
  the lab's first leader at seed 0 is n1 at t=27, and a leader's heartbeat
  timer is not reset by an append (`LabClientsTest`'s older comment says t=41).
- To commit one step while the next is half written, copy the next step's
  files aside, restore them from the index, verify, commit, and copy them back.

**Lessons from v1.23 (the builder's):**
- Verifying an export of the index (`git checkout-index -a --prefix=DIR/`)
  while writing the next step in the worktree keeps one Java job at a time
  and commits exactly what was verified, since the commit takes the index.
- A cluster test whose expected value comes from a run must be derived from
  the trace before it is pinned (the crash-looping learner's t=463: the last
  rise of its high-water mark at t=443 plus the minimum election timeout).

**Lessons from v1.22 (the builder's):**
- The walkthrough clicks while Play runs on wall-clock time, so its ticks and
  leaders differ from run to run (the planner's n5 chose n1; the builder's n1
  chose n2). Parity, not the ticks, is what it checks.
- A container restart can kill a foreground `verify`: check that the log ends
  with "complete JDK-only verification" before committing, and rerun it if
  not.
- When a reviewed prototype diff applies cleanly to the build (`git apply
  --check`), applying it and reviewing the result is faster and safer than
  retyping it; the audit's fixes then go on top as separate edits.

**Lessons from v1.21 (the builder's):**
- A long check that ends while the machine restarts can still be trusted, but
  only after checking that its log ends with the exit status and that no
  source file is newer than the log.
- A clause that the plan says no scenario reaches can be checked directly:
  a scratch jar without b.5's and m1's clauses gave EXP-0036's development
  tables byte for byte, so they decide nothing there.
- On a moved base, generated fixtures equal to the prototype's are a cheap
  first check; the key lines are still checked by hand against the rules.

**Lessons from v1.20 (the builder's):**
- Check early that a moved base leaves the plan's runs alone. v1.20's plan was
  prototyped on another lineage; the writers' traces at seeds 0 and 45, the
  fixture, and both development plans (6000 runs) were the prototype's byte
  for byte on the v1.19 build (`be80c5e`), so every derived value carried over.
- A test that loops over a `Map.of` meets its cases in an order that can
  change between JVM runs; the writer test loops over lists, so a failure
  names the same case every time.
- A measure that reads one fact from another (commits from applies) needs a
  test on the fact itself, in the package that owns it: the coupling test in
  `RaftClusterTest` fails before the timeline measures the wrong thing.

**Lessons from v1.19 (the builder's):**
- A prototype found a bug in shipped code. A property sweep written for
  retried keep-alives broke the monitor; a search on the unchanged build
  found the same floor violation without any retry. It landed as its own
  correction before the ADR, with a regression test on the exact schedule.
- A mutant the plan expects a test to kill can stop being distinct when the
  code moves: the planner's P14 removed the unretried keep-alive's floor,
  which after the correction is S0r; it was retargeted to the retried path.
- Check a plan's counts on the integrated base, not the prototype's: the
  catalog's demos per configuration were recounted (31) on the v1.18 code.

**Lessons from v1.17:**
- Gate a fix on the option it serves. The old-session guard (a FIFO client
  ignores a success from before its current session) changes nothing for a
  client without FIFO order, so every earlier trace stayed byte for byte.
- A rule that does several jobs is worth keeping simple. Naming only an
  outstanding predecessor keeps a window of 1 identical to a plain client,
  lets a write through when its predecessor's record is gone, and makes the
  oldest write never held.
- A pairwise prediction makes an experiment sharp when its counts are already
  known: EXP-0026's published rows fixed how many runs would hold, so
  EXP-0032 tested the pairing run by run instead.

**Lessons from v1.16:**
- An independent build audit checks the process as well as the code. It found
  that the gate's regeneration script ran every committed plan, so it would
  have run a pre-registered plan's held-out seeds before the pre-registration
  was pushed; the script now skips plans without committed datasets.
- A merge that compiles can still be wrong. v1.17 keeps an eight-argument
  `LabSetup` constructor, so v1.16's `withBatchReads` would silently reset its
  `fifo` flag after the merge; the plan expected a compile error. The audit
  ran a trial merge and wrote the test that catches it.
- A mutant the plan says a test kills may survive when the test stops one step
  short (T3, T10); longer scenarios, derived by hand first, killed them.
- Probe the code that lands, not the builder's: the audit's simpler re-check
  changed the lines of three builder mutants, which had to be re-targeted, and
  made a fourth (an equivalent) disappear.

**Lessons from v1.15:**
- A long background job needs a way to resume. A container restart stopped the
  regression after 493 of 933 mutants; because each mutant's result is a line
  in a log, the remaining 440 could be listed and run again without repeating
  any. A waiter that searches for a process by its command line must not match
  its own.
- Re-run a prototype's development runs on the code that will be committed.
  EXP-0030's 600 development rows were produced before the echo correction;
  run again on the corrected base, they matched row for row, so the
  pre-registered figures stood.
- Read an audit's evidence, not only its verdict. The plan auditor had
  reproduced its liveness finding for v1.16 in a scratch prototype, with the
  exact ticks, which made the fix cheap to accept and to test.

**Lessons from v1.14:**
- Probes question the code, not the rule. An independent planning pass for
  v1.16 read the probe-round protocol across a crash and found that a refusal
  of an earlier term echoed a round in a newer term; no mutant could have
  shown it, because the code did what ADR-0018 said. Have someone other than
  the author read a protocol rule against crashes and term changes.
- A prototype in a scratch worktree uses a long probe's wait well, as long as
  nothing of it reaches the branch before the earlier gate and the new ADR.
- Check a new golden master against an independent implementation of the
  rule: a short script over the printed trace recomputed the fixture's
  values before they were pinned.
- Check a pattern's explanation before writing it. Every configuration had
  exactly 24 gap runs at 200‰ on development seeds; the first explanation
  (identical runs in every configuration) was wrong. The seeds were the same
  only within each CheckQuorum pair; across the PreVote split the equal
  counts were a coincidence.

**Lessons from v1.13:**
- "Defensive" duplicates hide untested rules. The lease was cleared in three
  places and given up in two; the probe showed each copy could go without a
  test noticing. Keeping each rule in one place made every survivor a test
  to write, and one of those tests (echoes kept across a crash) found a real
  gap the duplicates had hidden.
- After restructuring code a probe found, rebuild the surviving mutants for
  the new structure and re-check them; write a few new ones for the new
  places the rules live.
- A probe script's label is a guess: "compile failure" meant "no summary
  line", which a test class failing in its initializer also gives.
- Find the root cause of a flaky harness before living with it. The
  walkthrough's lost clicks on Play (v1.11, v1.12) came from moving the window
  under Xvfb without a window manager: Java sometimes kept the old position,
  so every click aimed 20 pixels off. Not moving the window fixed it; three of
  three runs passed on the first click.
- A method's "because" is a claim to measure. EXP-0028's draft said both arms
  share the cut's target because nothing before the cut depends on the mode;
  the mode changes messages from t=55. The measured fact (the same target in
  80 of 80 development pairs) replaced it before commit.
- Count a scenario's inputs from its constants, not from memory: the drift
  demo hands 15 reads, and a test first written with 16 failed against code
  that was right.
- A safety assumption deserves a scenario that breaks it on purpose. A clock
  fault at a fixed tick shows the lease failing directly; seeded drift on every
  clock would have made the leaders that break the bound rare.
- A bound that holds beyond its stated value is still only a sufficient
  condition: no read was stale at 500, inside the demo's margin, and that says
  nothing about other scenarios.

**Lessons from v1.12:**
- Scope a hypothesis to the mechanism it rests on. "No duplicate in a `stop`
  run" rested on the stopping client, but the metric counted every client,
  and the visitors register again in both variants: 2 of 900 held-out runs
  refuted it. Development seeds had none.
- A check meant to load a plan must not run it. `experiment PLAN > /dev/null`
  ran the held-out seeds before the pre-registration commit; nothing was read,
  and the record says so. The unit test that loads every committed plan is the
  load check.
- Faults at fixed ticks make arms comparable, but what a client has in flight
  at the fault still varies: with jitter, `y=1` reached the leader before the
  cut in about half the seeds; under loss the write cut off was sometimes
  `x=5`. Derive both.
- Traces written for a fixture can find a hypothesis. A lossy fixture row
  showed a client that was alive losing its session; it became H6 and held on
  held-out seeds (19 of 100).
- Never write an identifier you have not looked up. A draft named a seed from
  memory; the trace gave another, and the claim was corrected before commit.
- A golden derivation in the ADR pays twice: the timeline derived for the
  demo checked the golden masters by hand and became H2's table, which held
  in every seed.
- Run each walkthrough under `timeout`. A walkthrough that fails leaves its
  window open, and the JVM with it: at the gate one stalled the gate script
  until the session stopped it. Its clicks on Play were lost twice in a row,
  then passed; the harness race is not gone.
- A long probe can outlive the session's worker. A restart stopped the
  regression after 53 of 662 mutants; each list resumed after its last
  finished mutant, which the `probe5.sh` output files make easy.

**Lessons from v1.11:**
- A tie between a timer and a message is a branch to derive. The readers'
  20-tick timeout equalled a batched follower read's latency, and the timer,
  scheduled first, won: development runs showed 45 answers for 36 reads.
  Deriving every read's latency tick by tick would have found it first.
- Let development data size each claim, not only shape it. The jitter-1
  load ratio reached 0.99 on development seeds, so "in every run" there was
  registered as "at least 90 of 100"; the held-out run then had all 100.
- Trace the mechanism behind a surprising comparison before writing it up.
  The leader's load fell with jitter because simultaneous probe rounds
  overlapping a write each brought a resend; a seed traced at jitter 0 and 1
  showed it.
- Read a "killed by compile failure" as a broken mutant. Two had never
  compiled since they were written, one since v1.5, and every probe record
  counted them as kills.
- A harness that passes on timing is not evidence. The walkthrough's first
  click on Play could be lost; it now waits for the window and checks that
  Play started.
- Golden masters catch what unit tests leave out, but only at their seed.
  Five probe mutants died in `verify` alone (a window-1 timer name, a request
  in the wrong term, reads left out of the finish tick, and a timeout of 21);
  each got a unit test. Survivors clustered where no demo goes: a seed where
  n1 does not lead, a client that abandons, a follower that crashes or is
  elected with reads queued.

**Lessons from v1.10:**
- Derive every tick of a scripted test before running it. Planning the
  ten-round test found a crash first: when the last round aborted an addition
  inside the learner's reply, the handler went on to read the learner's
  removed `nextIndex`.
- Form hypotheses on development seeds and test them on held-out ones.
  Development runs on seeds 1–100 broke three of my first claims before any
  registration: elections with timeouts 20–40 stalled at latency 10, "exactly
  4×latency" failed at latency 9 when a slow election deposed the new leader,
  and a snapshot threshold of 4 never fired. The registered run on seeds
  101–200 then supported every revised claim.
- Read new tests for assertions that cannot fail. Two placeholders (a
  tautology and a conditional that compared nothing) were caught in review,
  before the first run.
- "Printed only when set" keeps old output only if earlier runs never set the
  field. The transfer flag is set in every transfer's election, so the
  `handover-transfer` golden master changed, on those lines only.
- A catalog rule can live only in a test: every demo's own cluster is the
  demos' five nodes (ADR-0015), so the `add` demo's four-node cluster had to go.

**Lessons from v1.9:**
- Run the whole test suite before every commit, including one that only adds a
  plan or a dataset. A test lists every committed plan; adding EXP-0024's broke
  it, and only the probe's control copy noticed (`1901a84` fixed it).
- A script that edits several places must stop the commit when one edit fails.
  A failed multi-edit wrote nothing, the chained commit went ahead, and a
  correction commit followed.
- Check every exploratory claim against a trace before writing it. "All
  snapshots went to followers that never crashed" was wrong in 3 of 14 runs.
- A change to where a log starts reaches every reader of an index: the
  monitor, the cluster, the timeline, the read model, and a scenario's crash
  rule. Grep every caller of `log()` before calling the change done.

**Lessons from v1.8:**
- Trace the first hand-checked run of every variant before writing hypotheses.
  ADR-0019 expected a lost target to cost what a crash does; the trace showed a
  split vote among three survivors, and the experiment confirmed a larger cost.
- A scenario's load can drift: with jitter, writes handed every 10 ticks took up
  to 12 each, so the "target is caught up" claim failed in about a quarter of
  the jitter runs. Derive the load's own timing, not only the protocol's.
- Check a plan with `report` limits before registering it: `report` refuses
  more than eight scenarios with series lines. The split was recorded as an
  amendment before any run.
- Anchor a scenario's later ticks to the event they follow (here the crash), so
  a plan's longer timeouts cannot reorder them.

**Lessons from v1.7:**
- A deadline in a scenario is a branch of every hypothesis. EXP-0020 and
  EXP-0022 both lost a hypothesis to a deadline the ADR itself described. Before
  registering, list the scenario's branches and say for each which way it
  pushes the measure.
- A timing window derived on paper is a claim to measure. EXP-0022 measured
  the window CheckQuorum leaves for a stale read (the closest margin was one
  tick) instead of reporting only that no stale read occurred.
- When a protocol needs to know which request a reply answers, carry an echo.
  The probe field printed only when set kept every earlier trace unchanged.

**Lessons from v1.6:**
- When a feature generalizes a constant, run every scenario on the new values.
  The `client` demo's crash rule silently assumed two ticks of latency; a test
  over latencies 1–3 found it.
- A "no difference" hypothesis needs a tolerance fixed before the run. EXP-0021
  took three standard errors from EXP-0019's spread and stated the chance of a
  false failure (about 3% over 12 comparisons).
- To compare across time scales, scale the run length too. Two plans kept every
  cluster at 20 minimum timeouts per run, with no unmatched runs.

**Lessons from v1.5:**
- Derive a hypothesis's mechanism through every branch of the scenario, not
  only the designed one. EXP-0020's H3 and H4 failed because the crash
  deadline, written in the ADR, was left out of the derivation.
- When two arms differ in one decision only, predict that everything else is
  equal. H5 (identical traffic in 120 pairs) is the experiment's strongest
  evidence that deduplication is free here.
- Keep compatibility visible: overriding `toString` kept every golden trace,
  and the tests pin both the old and the new form.

**Lessons from v1.4:**
- When a feature generalizes a fixed value, make the old value a control arm:
  EXP-0019's five-node, heartbeat-8 cluster reproduced two earlier datasets
  row for row, and a unit test checks the same in miniature.
- Add columns only when they carry information. Constant columns would have
  broken every committed dataset.
- A summary computed by the tool beats one computed by a scratch script: the
  new timeline summary reproduced EXP-0017's and EXP-0018's hand-computed
  means, so those numbers are now checkable with the JDK alone.

**Lessons from v1.3:**
- Keep new measurements out of committed tables. The timeline and series
  tables are separate files, so all six earlier datasets still regenerate byte
  for byte.
- Check a new measure against an independent one. The timeline reproduced
  EXP-0011's manual replays, and the golden master's hand-checked trace pinned
  its exact values.
- Look for edge cases of a metric's definition in the data (EXP-0017, seed 14),
  and record them rather than redefining the metric after the run.

**Lessons from v1.2:**
- Design the scenario that can show a feature's *benefit* together with the
  feature (`stale-leader`); an existing scenario may only show its costs.
- Derive bounds from the rule before the run (at most 3 lost commands). A
  hypothesis that fails in one pair is reported as "not supported", with its
  mechanism, not explained away.
- Charts beyond ten bars need more width; look at every chart before recording.

**Lessons from v1.1:**
- When an experiment's scenario cannot proceed (no leader to place a partition
  around), record the aborted attempt and the deviation before rerunning. Never
  drop the run quietly.
- When a test's liveness premise fails under a new option, do not weaken the
  original test. Write a separate test that asserts safety and records the
  liveness outcome exactly.

Owner items still open: the student's explain-back (study plan items 1–39),
rehearsing and rewriting the presentation, course rules, a license, CI billing,
and a run of the laboratory on a real desktop.
