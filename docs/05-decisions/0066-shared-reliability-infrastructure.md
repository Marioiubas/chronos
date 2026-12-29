---
title: "ADR-0066 — Phase 2: one reliability toolkit for several Noetform repositories"
type: adr
status: accepted
created: 2026-12-22
updated: 2026-12-23
tags: [chronos]
---

# ADR-0066 — Phase 2: one reliability toolkit for several Noetform repositories

**Status: accepted 2026-12-23 with the recommended [answers](#questions-for-the-owner). P1 is built
([EXP-0070](../06-experiments/EXP-0070-negative-controls.md)) and found one wrong check, corrected in
[ADR-0067](0067-i7-across-restarts.md). P2 is [built](#p2-as-built),
and so are P3 ([EXP-0071](../06-experiments/EXP-0071-minimize-by-component.md)), P4
([EXP-0072](../06-experiments/EXP-0072-generated-schedules.md)), P5 (as built, below) and
P6 ([EXP-0073](../06-experiments/EXP-0073-campaign-file.md)). The format is proposed as draft
[IntelligenceOS#17](https://github.com/Marioiubas/intelligenceos/pull/17).** This ADR
covers Phase 2 of the owner's directive of 2026-12-20. Phase 1,
the ComputeMesh campaigns, ended with
[EXP-0069](../06-experiments/EXP-0069-computemesh-1.3.0-campaign.md).

## Context

The directive asks for seven things after the ComputeMesh campaign, and says to "inspect existing
implementations before introducing new abstractions". This is what exists at `270ee59`:

| Directive item | What exists | What is missing |
|---|---|---|
| 1. Reusable target adapter | Two models, Raft and ComputeMesh, chosen by hand-written matches | `differential` accepts only `"computemesh"` as a system, and only a ComputeMesh trace gives an outcome |
| 2. General scenarios and observations | `chronos-scenario/1`, `-observation/2`, `-prediction/1`, `-differential/2` | ComputeMesh's name is inside the observation's evidence class |
| 3. Campaign specification | None. A campaign is an ADR, a list of scenario hashes in the harness, and shell scripts | One file that says what was to be run, so that a missing run is noticed |
| 4. Multi-component minimization | `minimize` ([ADR-0049](0049-fault-exploration-and-minimization.md)) | See the measurements below |
| 5. Regression corpus | Two saved contracts (`exp-0059`, `exp-0069`) and defects recorded in ADRs | One list of what was found, where, and whether it is still found |
| 6. Generated fault schedules, coverage | `explore` runs hand-written lists of values | Generation, and any measure of what was covered |
| 7. Independent oracles, negative controls | Checkers that read only the trace; harness judges written separately | See the measurements below |

### What was measured for this proposal

All of it ran in a scratch folder, on simulated runs only. Nothing was committed but this text.

1. **Ten of the 15 batch checks can stop working without any test noticing.** Each check in
   `computemesh/check.rs` was silenced in turn, and the ComputeMesh tests were run: the prediction, model-pair
   and baseline tests for every check, and for the ones they missed the whole library suite (735 tests). For
   `i1`, `i2`, `i3` and `i5` to `i11`, everything still passed. No committed prediction has ever failed one of
   them either. `h1` to `h4` are noticed, and so is `i4`, but `i4` only by the recorded baseline. The service
   checks `s1` to `s6` and `s8` have tests that make them fail; they were not silenced here. This does not say
   that a check is wrong, only that nothing would tell us.
2. **`minimize` does not know services.** C1-1's scenario, enlarged to three replicas, came back with three. One
   replica is enough.
3. **`minimize` cannot remove a held disk.** A hold and its release are only valid together, and it removes one
   event at a time. An added hold that has nothing to do with the failure stayed. An added
   partition, and an added crash with its recovery, were removed.
4. **"Earlier" can make a failure less plausible.** In C1-1 the disk is held for 56 ticks (14 s).
   After minimizing it is held for 94 (23.5 s), because each event is moved earlier on its own.
5. **Generated schedules do find the C1-1 failure.** 1,029 schedules of one stop, one held disk and one coordinator restart
   took about 2 s. 21 failed a check, always `s1`, the one C1-1 fails. They gave only 210 distinct traces, so
   most of the runs repeated another. This is not a discovery: the grid was chosen
   by someone who knew the answer.
6. **One invalid schedule stops a whole space.** `explore` refuses all runs if one is invalid, as a
   coordinator restart while its disk is held is. The 42 invalid combinations had to be left out by hand.

### Two facts from outside this branch

- **A second target already exists as a proposal.** Chronos draft PRs #3 and #5 model Sandbox.
  They search every interleaving instead of running seeds, and they bring five formats of their
  own (`chronos-sandbox-prediction/1`, `-counterexample/1`, `-exploration/1` and two for leases). That
  is what the directive warns against: a competing schema per adapter. They are not accepted.
- **`contracts/` is not on IntelligenceOS's default branch.** It exists only in draft
  IntelligenceOS PR #12. Its own rules, and [ADR-0051](0051-shared-simulation-evidence-contract.md), admit a
  format once something in IntelligenceOS reads it. Nothing there would read a campaign file today.

## Decision

Six milestones, in this order. Each is finished and verified before the next. Checks come first,
because everything after them relies on them.

### P1. Every check must be shown to fail

- **A negative control for every check**: a short trace, or a model with one rule broken, that makes the
  check fail. Where the model cannot break the rule, the trace is altered by hand and says so.
- **A test lists all checks** and fails if one has no control, so a new check cannot arrive without one.
- **If a control shows that a check is wrong**, that is a model error (ADR-0052 §7, kind 1): it gets a new
  model version and a triage of the campaigns that relied on it. Old outputs are not rewritten.
- **Result (2026-12-23).** 28 of the 85 places that report a violation could be silenced without a library test
  noticing; now none can. One check is wrong: `i7` does not see a job that a restart restores as cancelled and
  that is then assigned again. No recorded output depends on it. It is corrected under a
  new name ([ADR-0067](0067-i7-across-restarts.md)).
- **What this does not give.** The model's checks and the harness's judges are separate code, but both
  come from the same reading of ComputeMesh. Controls do not make them independent. That needs a
  reviewer who did not write them.

### P2. The target interface

A trait in `rust/src/target/`, taken from what the two models already share. It is not designed for repositories
nobody has read.

| A target gives | Today in |
|---|---|
| Its name, title and pinned source revisions | `computemesh/version.rs` |
| A reader for its scenarios | `scenario/file.rs` |
| One run: trace, invariant report, outcome text | `app/scenario_run.rs`, `differential::outcome` |
| Its reductions, for `minimize` | `exploration/minimize.rs` |
| Its events, for generation (P4) | new |

- **Raft and ComputeMesh move behind it.** Raft has no real system to compare with, so its outcome is absent and
  `predict` goes on refusing it.
- **The formats stay.** `system.name` may name any registered target. The evidence class becomes
  `implementation test (TARGET, local host)`, which for ComputeMesh is today's text. A file that
  is accepted today is still accepted, and gives the same bytes.
- **No new format per target.** A target that needs a field nobody has proposes a new version of
  the shared format. The Sandbox models would have to fit this, or show why they cannot, before they are accepted.
- **Harnesses stay in the target's repository.** Chronos starts no process. The three ComputeMesh
  harnesses share only about a third of their lines (492 of the 1,356 in the 1.3.0 one
  are also in the rc.9 one, in order). So no shared harness library is proposed. Instead a command, `observation-check
  FILE`, lets any harness check its output.

#### P2 as built

`rust/src/target/` holds the trait `Target`, the list `ALL`, and one file for each of Raft and ComputeMesh. `scenario`,
`explore`, `minimize`, `predict`, `compare`, `observation-check` and `verify-evidence` ask the list; none matches on a model.

- **Split in two.** `Target` is what Raft and ComputeMesh share. `Predictable` is what `predict` needs, and only a
  target with a real system has it. Raft has no real system, so there is no outcome to leave empty.
- **An exit code is optional.** `cmesh wait`'s rule moved to `computemesh/outcome.rs`. A target without such a command
  may not report `exit_codes`.
- **The events are not there yet.** P4 adds them with their first user.
- **The formats are tried with a second real system**, one that exists only in the tests. Its observation is refused by
  the real list, accepted by the test's list, and refused in ComputeMesh's evidence class or against a
  ComputeMesh prediction.
- **`target` uses `app`**, because a Raft scenario is a plan that may name scripts, and `app` reads those. Moving
  that reading would have been a second change.

**No output changed.** The builds before and after ran 1,070 commands on every committed scenario, space, prediction
and observation, and on 17 bad inputs. Exit status, printed text and the 2,719 files written were the same. Left out of
that comparison are only the build's own revision and source digest, and the digests of files that contain them.

### P3. Minimizing sequences across components

- **By component first, then by group, then one at a time.** Events are grouped by what they act on (coordinator,
  worker, disk, network, client). A pair such as hold and release is one group.
- **Services shrink too**: fewer services, fewer replicas, no health check.
- **Gaps shrink before events move earlier**, so a 14 s hold is not stretched to 23 s.
- **Chosen by `passes=2`.** The default stays, so the committed benchmark results keep their bytes.
- **"Component" here means a part of one target.** A sequence across repositories needs a model of two
  targets at once. That is Phase 4, and is not designed here.

**As built** (`rust/src/target/components.rs`). A target lists its sets of reductions, and `passes=N` picks one. Raft
has only the first, because its scenario files name no events. A job is a group too: its submission, its cancels and the
faults on its replicas go together, and later jobs are renumbered. A group moves earlier only as a whole, and its end only
comes closer, so no hold gets longer.

### P4. Generated schedules, and what they covered

- **`chronos-space/2`** adds a `generate` block to today's format: which events, on which ticks, and at most how many.
  All combinations are run in a fixed order, or a seeded sample if there are more than the limit of 10,000.
  `/1` files are read as before.
- **Invalid combinations are skipped and counted**, never hidden.
- **A coverage table** says, per space: runs, skipped combinations, distinct traces, which checks were
  exercised, and which event struck in which state (for example, a coordinator crash while a start was being saved).
- **Coverage is not correctness.** It says which cases were tried in the model. A percentage is never shown as a
  reliability figure.
- **The test of its worth** is the defects already known. With only the event kinds given, and a grid not
  tuned to the answers, how many of CM13-04, CM13-05, CM13-06 and C1-1 does it find, in the model versions that have them?
  The answer is reported whatever it is.

**As built.** The block names `events` (each with what it acts `on`, how long it lasts, `for`, and its own `at_most`,
1 by default), `ticks`, `at_most`, and optionally a `sample`. A space too large for the limit is refused unless it has a sample.

- **Fewer events come first**, so the first failure in a table is also one of the shortest.
- **Two events on one thing at the same time are invalid**, such as two outages of one worker. The model would accept
  them, but the second would do nothing.
- **An event that is invalid at every tick is refused**, because it is a mistake in the file.
- **A state is worked out from the run's notes**, in `rust/src/target/strikes.rs`. It is as fine as those notes and no finer.

### P5. The regression corpus

- **`rust/corpus/`**: one entry per confirmed finding, starting with those four.
- **An entry holds**: the finding, its kind (ADR-0052 §7), affected and fixed revisions, evidence class,
  the scenario with its SHA-256, the environment and artifact digests of the real runs, and the upstream test, if any.
  It points to committed files and copies nothing. What was not recorded at the time is written as `not recorded`.
- **`corpus-check`** runs every scenario again: the affected version must still fail and the fixed one must
  pass. It is a test of Chronos's models, not of ComputeMesh.

**As built.** `rust/corpus/` holds CM13-04, CM13-05, CM13-06 and C1-1 as `chronos-corpus/1`, and all four behave as recorded.
The test suite checks them on every run.

- **One scenario, two models.** The same file runs on the affected and the fixed version, with only the model's name changed.
- **The failure must be the recorded one.** The affected version fails its check and no other. The fixed one fails
  none, and must really exercise its check.
- **Added on 2026-12-29: a check that the affected version had not promised yet** ([EXP-0105](../06-experiments/EXP-0105-neuralsurgeon-campaign-triage.md)). Its model asks it as a hypothesis, which used to count for nothing here. Such an entry is met if that check fails and no
  other check does, promised or not. That is stricter than for a promised one, and the output says which was applied.
- **The revision must be the model's.** An entry that names another source revision than the model was read from is refused.
- **C1-1 has no fixed version**, so only its failure is checked.
- **Real runs of rc.4 to rc.7 are not committed.** The entries give the digests of the kept observations, read on
  2026-12-23. Chronos cannot check those. It checks the digests of committed files.
- **`not recorded`** stands 9 times in CM13-06, for an rc.6 run known only from a remark in ADR-0057, and once in
  CM13-04, for the rc.4 archive. The command counts them.

### P6. The campaign file

- **`chronos-campaign/1`** states, before anything runs: the target's repository and revision,
  the binaries' digests, each scenario and prediction with its SHA-256, runs per platform, how long
  evidence is kept, and who must review.
- **`campaign FILE OBSERVATIONS DIR`** compares everything at once. A missing, extra or inconclusive run is
  listed, and the campaign is then `incomplete`, never a pass.
- **It must reproduce EXP-0069**: written afterwards for that campaign, it must give the same 8,350
  verdicts per host. It then says that it was written afterwards.
- **Research pins only.** The file has a fixed field saying that it accepts nothing. It never names an Alpha 001
  or a release pin as its own.
- **Then a draft pull request to IntelligenceOS** adds it to `contracts/`, based on PR #12's branch, and not
  before a campaign has used it. It is merged by the owner or not at all.

**As built** ([EXP-0073](../06-experiments/EXP-0073-campaign-file.md)). EXP-0069 is reproduced and the same campaign without
one observation is `incomplete`. The owner approved the proposal: draft
[IntelligenceOS#17](https://github.com/Marioiubas/intelligenceos/pull/17) adds the format to `contracts/`, marked "no consumer yet". It is not merged.

- **Three statuses**: `agrees`, `differs`, `incomplete`. A gap comes before a discrepancy. None is called a pass.
- **Four kinds of gap**: missing, extra, inconclusive, and refused. A run is refused if its binary, archive, revision, harness,
  scenario or evidence class is not the stated one, or if it is a copy.
- **Fixed fields**: `accepts` can only be `nothing`, and `pins` only `research`. There is no field for a review done, only
  for who must review.
- **Evidence is kept at least 30 days.** A file that says less is refused.
- **Two facts are read from `volatile`**, which `compare` ignores: the binary's digests, and how the harness says the run
  ended.
- **`verify-evidence`** works the status out again from the gaps and discrepancies. `envelope` takes no campaign.
- **`corpus-check` shares its strict reader**, now `rust/src/app/strict.rs`.

## Alternatives

- **Start with the adapter, as the directive lists it.** It would put a shared
  interface on top of ten checks with no control. The order is changed for that reason only.
- **Add CodeProof as the second target now.** It is the first Phase 3 campaign and needs its own ADR and a reading of
  its current source. Here its commands were only looked at: a gate takes files and exits
  0, 1, 2 or 3, which fits "scenario in, outcome out". That is a hint, not a design.
- **Accept the Sandbox models first.** Their search of every interleaving is stronger than seeded
  runs within its bounds. But their formats would then become the second set to support.
- **A shared harness library.** It would tie the repositories to one another, for a third of the code.
- **Skip the campaign file and keep scripts.** Scripts worked for 460 runs, and nothing but care checked that all
  460 were there.

## Consequences

- **Java is untouched**, as are its fixtures and datasets. Everything is in `rust/`, with the
  standard library only.
- **P2 changes much code and no output.** The baseline of [ADR-0063](0063-one-computemesh-services-model.md)
  guards ComputeMesh, and the parity tests guard Raft. A changed byte means the change is wrong.
- **P1 may bring bad news** about past campaigns. That is its purpose.
- **Not in Phase 2**: partial-order reduction (P4 only counts duplicates), campaigns spread over ComputeMesh,
  TLA+, calibrated timing, and Studio views.
- **Evidence classes do not change.** Everything P1 to P5 produce is a simulated result. Only P6 handles
  implementation tests, and those are not acceptance.

## Validation

| Milestone | Done when |
|---|---|
| P1 | Silencing any check makes a test fail, tried for each one |
| P2 | Every committed output is reproduced byte for byte; an observation of an unregistered system is refused |
| P3 | The enlarged C1-1 comes back with one replica, no unrelated hold, and a hold no longer than it began with |
| P4 | The four known defects are looked for and the result is recorded; the same file gives the same bytes |
| P5 | All four entries are checked, and an entry with a wrong digest is refused |
| P6 | EXP-0069 is reproduced; the same campaign with one observation removed is `incomplete` |

Each also runs the Java and Rust gates and is reported in the directive's format.

## Questions for the owner

The owner accepted all four recommendations on 2026-12-23.

1. **Is this order right, with checks first and the adapter second?** Recommended: yes.
2. **May P1 to P5 follow one another without asking at each?** They change only Chronos's own branch.
   Recommended: yes, stopping if P1 finds a wrong check. P6's pull request to IntelligenceOS would still be asked for.
3. **What should happen to the Sandbox drafts, #3 and #5?** Recommended: leave them as they are until P2 exists, then
   decide with the Phase 3 ADR for Sandbox. CodeProof stays first, as the directive says.
4. **May the campaign format go to `contracts/` although nothing in IntelligenceOS reads it yet?** The directive asks
   for it there, and that folder's rules ask for a reader first. Recommended: yes, as a draft marked
   "no consumer yet", merged only when there is one.

## Relationships

- Builds on [ADR-0046](0046-scenario-interface-and-reports.md), [ADR-0048](0048-codeproof-acceptance-reports.md),
  [ADR-0049](0049-fault-exploration-and-minimization.md), [ADR-0051](0051-shared-simulation-evidence-contract.md),
  [ADR-0052](0052-computemesh-real-system-differential.md) and
  [ADR-0063](0063-one-computemesh-services-model.md). It replaces none of them.
- Numbers: 0058 is used by draft PR #5. 0066 was free on every branch on 2026-12-22.

## AI assistance

Drafted by Claude Code. The student should be able to explain why a check that has never failed proves little,
and why the interface is taken from two existing models instead of being designed for eight repositories.
