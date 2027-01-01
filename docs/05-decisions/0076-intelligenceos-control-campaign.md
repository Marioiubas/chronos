---
title: "ADR-0076 — Phase 3, fifth campaign: IntelligenceOS's decisions"
type: adr
status: accepted
created: 2026-12-31
updated: 2027-01-01
tags: [chronos]
---

# ADR-0076 — Phase 3, fifth campaign: IntelligenceOS's decisions

**Status: accepted 2026-12-31,** with the recommended answers to the [questions](#questions-for-the-owner). The repairs are merged since the same day ([T1 to T10](#the-ten-findings)). The ADR covers the last item of Phase 3 in the owner's directive of
2026-12-20: "IntelligenceOS: end-to-end orchestration, operational posture, explicit simulation gates, deployment eligibility and rollback."

**In short:** IntelligenceOS collects evidence in a ledger and decides from it which model may serve, when to go back to an older one, and whether a gate passes. Trials by hand found the ledger
strong: no record was lost or damaged by 300 kills or by 160 writers at once. They also found ten faults or open questions in the decisions made from it. Most need a disk error, two people
acting at once, or a certain order of steps. The plan is to repair first and then run a campaign on these decisions.

**The faults stayed private until their repair was merged** (question 3), on 2026-12-31 as IntelligenceOS's commit `f9a021b`. Now they are written [below](#the-ten-findings).

## Context

### What was read

- **IntelligenceOS's default branch, `claude/sharp-ritchie-udj99b`, at `209ae9fa5ff3c442b82ed1c0ed72d6d4bc505f85d23f33e1a994f5f63a733af0`** (2026-12-25). There is no `main`.
- Read in the source: the ledger, posture and its groups, deployment and rollback, the router, the gateway, the policy approval, the control API, evaluation, training, and how reports of
  CodeProof and NeuralSurgeon are read.
- Read as well: the documents on architecture, threats, posture groups, integration and the control API, and the names of the tests.

### Which parts are stable enough to model

The directive forbids models of "interfaces that have not been stabilized or reviewed".

| Part | State on 2026-12-31 | Model it now? |
|---|---|---|
| The ledger: append, order, verify | Documented; the evidence format v1 is called "stable" and "frozen" | Yes |
| Posture, its two groups, gates | Documented and merged; the groups had an independent review. Their page still says "not merged" | Yes |
| Deploy, rollback, promote, policy approval | Documented (`ARCHITECTURE.md` §8, `CONTROL_API.md`), tested | Yes |
| The gateway: which model answers, on what evidence, and the audit record | The same, with a threat model | Yes, the decision. Not the content, the streaming or the prices |
| The chain from a training run to a deployment | Documented | Yes, as an order of records |
| `model_evaluation` | `v1alpha1`: "may still change" | Only the fields the router reads |
| Evaluation spread over ComputeMesh | Documented; needs a cluster, and ComputeMesh had its own campaign | Not now |
| Chronos's campaign files and Sandbox's composition as contracts | Open drafts (pull requests 15, 17, 20) | No |
| The Studio, agents, MCP, the import from Sandbox | Moving, or no part in these decisions | No |

No independent review of the whole program is recorded. What makes these parts fit to model is that their rules are written down and that the branch has not changed since 2026-12-25.

### What it does

One program, `intelos`, with one ledger file for each workspace. Every command opens the ledger, reads, decides, and may add a record.

- **An evaluation** records whether a model is good enough for a task.
- **A deployment** makes a name such as `orders` point to a model. It is refused without a fresh, passing evaluation of the same weights under an approved policy.
- **A rollback** points the name at the model it served before.
- **The gateway** runs all the time. It reads the ledger again every five seconds, chooses a model for each request or refuses it, and records what it did.
- **A gate** answers pass, fail or inconclusive from the newest evidence. Simulation evidence has its own verdict and never decides the operational one.

So two kinds of things can go wrong: the evidence changes between the reading and the decision, or it cannot be read or written at all.

### What a trial by hand showed

The program was built from that commit and run on Linux x86_64 with Rust 1.97.0. Each trial had its own workspace and a small stand-in for the model server. **These are trials, not campaign evidence:** the scripts are not
committed, and the campaign must reproduce each result from a committed harness.

**What held:**

- **The program's own tests** pass here: 150 of 150.
- **Kills.** 300 deployments were killed at a random moment. In 96 the program had already said "recorded", and none of these records was missing. The chain was intact.
- **Many writers.** 160 programs wrote at once: every record is there and the chain is intact. In 360 first writes to a new ledger, 3 ended with a clear error that the file was locked. Nothing was lost.
- **Refusals.** A deployment without evidence, with a failing or with an outdated evaluation, or under a policy that was changed without approval, was refused and left no record.
- **A failing evaluation after a deployment** stops the gateway from using that model. It took 5.1 seconds, which fits the documented five.
- **A ledger that cannot be written** makes the commands end with an error, and nothing half-written stays.
- **Evidence that claims to be a simulation and is not** never counted as a pass.

**What did not hold:** ten findings, T1 to T10. Three of them come first. Five contradict a sentence in IntelligenceOS's own documents directly. For the others, the documents say nothing about the case, or cover it only in part.
No trial tested an attack, and none tested whether data can reach a place that the policy forbids; IntelligenceOS's own tests do the second.

**Seen, and not a fault:** a running gateway keeps the policy it started with, even after a stricter one is approved. That is documented.

**Not tried:** a real language model, macOS and Windows, a cluster, and the ledger on a network drive.

### The ten findings

Seen at `209ae9f`. All are repaired in IntelligenceOS's [pull request 21](https://github.com/Marioiubas/intelligenceos/pull/21), merged on 2026-12-31 as `f9a021bb3a5efcef585e1a9a177a56fe3512d435c8e86ddb14c83637aa9f9498` with 18 tests from Chronos ([EXP-0113](../06-experiments/EXP-0113-intelligenceos-repair-on-linux.md)).

| | What happened at `209ae9f` | Since the repair |
|---|---|---|
| T1 | A rollback skipped the check of the training run: a model whose weights no training run had made came back into use, although a deployment of it was refused | A rollback makes the same check. A waiver counts again only for the same training run |
| T2 | A gateway that could not read the ledger went on with its last evidence, without an end | After three missed refreshes (15 s) it answers 503 |
| T3 | A gateway that could not write the ledger answered requests, and no record showed them | The decision is written first. If that fails, nothing is sent and the answer is 503 |
| T4 | The same report whose check failed now, or that was read with a stricter threshold, was "already recorded", and the old pass counted | The result of the check is part of the record's identity. A result that comes back after another one is a new record |
| T5 | A failing evaluation that arrived between the check and the record did not stop a deployment (80 and 74 of 250 rounds) | Check and record are one transaction. Newer evidence makes the decision start again, up to three times |
| T6 | A rollback could undo a deployment that it had never seen, and name the wrong predecessor (200 and 195 of 250 rounds). Two people who each rolled back once ended where they had begun | The same transaction. A rollback can also name the deployment it undoes |
| T7 | A record from a clock that was ahead stayed fresh for as long as the clock had been ahead | More than five minutes in the future is outdated |
| T8 | An evaluation of the first part of the data passed and could be deployed | It can fail, but never pass |
| T9 | A promotion compared the candidate with an evaluation of weights that were no longer in use | It is refused until the weights in use are evaluated |
| T10 | A project whose commit could not be read, or a binding of a wrong shape, counted as unchanged | Both are outdated |

**The first repair left two gaps,** found when it was tested. Repeating a check so that it failed, passed and failed again still ended with a pass (T4). A gateway whose own log could not be written gave no answer at all (T3). Both are repaired in the same merge.

**Two decisions were the owner's:** to refuse what cannot be recorded (T3), although a full disk then stops the gateway, and that a part of the data is never enough (T8).

**Left as it is, on purpose:** after deployments a, b, c, two rollbacks give b and then c again. An envelope with the same bytes as an earlier one is that earlier one.

## Decision

A campaign on these decisions, with what ADR-0066 built and no new format.

### The model

A new target in `rust/src/target/`, with the model name `intelos-control-209ae9f`. If the faults are repaired first, the repaired commit becomes a second name.

- **Parts:** one ledger; the configuration and its approved digest; up to three programs that run commands (deploy, rollback, promote, ingest, evaluate, approve); one control API; one gateway with its cache; one clock.
- **A step is one read of the ledger, one decision, one append, or one answer to a request.** The order of the steps is what the campaign varies.
- **Faults:** a kill before or after any step; the ledger not readable or not writable for a while; a clock set forward or back; evidence, weights or policy that change between two steps of another program.
- **Verdicts are inputs.** The model does not measure a model or compute a statistic. It is told that an evaluation passes, and it knows for which weights, data and part of the data.
- **Simulation evidence is an input too,** with its group already decided. Which records belong to which group has its own tests in IntelligenceOS.

### What it checks

"Promised" means that IntelligenceOS's own documents say it. Where they do not, a failure is a question for the maintainer first, not a defect.

| | Check | Promised? |
|---|---|---|
| `w1` | A deployment is recorded only if, at that moment, the newest evaluation passes, is fresh and is of the pinned weights | Yes, `control.rs`, `VISION.md`. "At that moment" is this ADR's reading |
| `w2` | Rollback and promote refuse what deploy refuses | Yes for rollback, `CONTROL_API.md`; for promote, its own list in `ARCHITECTURE.md` §8 |
| `w3` | No deployment is recorded unless the policy in force is the newest approved one | Yes, `ARCHITECTURE.md` §8 |
| `w4` | The gateway uses a model for a task only on evidence that passes and that is at most one refresh old | Yes, "fail closed", `THREAT_MODEL.md`. For a ledger that cannot be read, nothing is said |
| `w5` | Every request that is answered or refused by policy has its audit record | Yes, `gateway.rs`, `VISION.md`. For a ledger that cannot be written, nothing is said |
| `w6` | Missing, outdated or unverifiable evidence never counts as a pass | Yes, `README.md` |
| `w7` | When a check is repeated and its result changes, the newer result counts | In part: "newest verdict", but equal input is recorded once |
| `w8` | A deployment names the one it really replaced, and a rollback undoes what its operator saw | The control API orders its own writes for this. For several programs, nothing is said |
| `w9` | Simulation evidence never makes a gate without requirements, a deployment or a route pass | Yes, `POSTURE_GROUPS.md` |
| `w10` | What was reported as recorded is there after any kill, and the chain is intact | Yes, `ARCHITECTURE.md` §2; for a kill, not stated |
| `w11` | A refusal leaves no record, and the exit status agrees with the verdict | Yes, `CONTROL_API.md`, `ARCHITECTURE.md` §7 |

Every check gets a negative control in the model.

**Since W1 there are seven more,** `w12` to `w18` ([EXP-0114](../06-experiments/EXP-0114-intelligenceos-control-model.md)). A check has one rule, and the repair promises more than before. `w13` and `w14` are parts of `w5`: a refusal, and a gateway that dies.

### Milestones

Each is finished and reported before the next. W1 and W3 change only Chronos.

**W1 is done** (2027-01-01, [EXP-0114](../06-experiments/EXP-0114-intelligenceos-control-model.md)). Both models give what the trials showed. They also show one small gap that is left at `f9a021b`, and the real program has it: a deployment is recorded although the data set changed, or the evaluation became too old, after it had looked.

**W2 is done** (2027-01-01, [EXP-0115](../06-experiments/EXP-0115-intelligenceos-control-harness.md)). The harness is the draft pull request [IntelligenceOS#23](https://github.com/Marioiubas/intelligenceos/pull/23). 1,360 runs of the real program agree with the model, and 93 of 97 damaged copies are caught; for the other four it says what protects instead. EXP-0115 names the safeguards that no copy covers. The harness also found an error of the model, in the time that a record gets. Corrected models (`+m2`) are in place ([EXP-0116](../06-experiments/EXP-0116-intelligenceos-record-times.md)), and W3 uses them.

**W3 is done** (2027-01-01, [EXP-0117](../06-experiments/EXP-0117-intelligenceos-control-predictions.md)). 617 scenarios and 1,204 predictions, and none has run. The first version, 614 scenarios, was replaced before any run: an independent AI review expected a quarter of it not to come out. **So two things were reopened, and it is said here openly.** The harness of W2 was corrected in the draft pull request (`675ed8e` became `857546f` and then `5d3a7ea`), which goes beyond "W3 changes only Chronos". And the model got a third revision, `+m3`, which W3 uses instead of `+m2`.

**W4 is done** (2027-01-01, [EXP-0118](../06-experiments/EXP-0118-intelligenceos-control-runs.md)). 12,040 runs, all kept and counted. 616 of 617 scenarios decide as predicted at both commits. One does not, `chains-from-the-api-11`: the model lets a request wait for the control API longer than the program does. The prediction was not changed, and counts as not met. No check found a new fault of IntelligenceOS. 73 of 98 damaged copies of the program are noticed by the campaign; 23 of the other 25 only by W2's known scenarios.

**W5 is done** (2027-01-01, [EXP-0119](../06-experiments/EXP-0119-intelligenceos-campaign-triage.md)), and the campaign with it. An [AI review](../06-experiments/ai-review-intelligenceos-runs.md) supports the runs and corrected parts of EXP-0118. The one discrepancy is an error of the model (kind 1); a corrected model predicted 36 new schedules rightly. An error of the harness that changed no run (kind 2) is corrected. Two small gaps are left for IntelligenceOS (kind 4): data, age or configuration that change before a deployment is recorded, and a training that leaves half of its record. `IO-1` to `IO-11` are in the corpus. The [report](../06-experiments/intelligenceos-campaign-report.md) is for the owner to paste. No person has reviewed the campaign, and it accepts nothing.

| | Work | Done when | Shown wrong if |
|---|---|---|---|
| W1 | The model, the checks with controls, scenarios for T1 to T10 and for what held | It gives those results as observed, and breaks no check in the fault-free controls | It needs a rule that is not in the source to do so |
| W2 | A harness in IntelligenceOS as a draft pull request: the real program, a stand-in model server, and faults placed at a named read or write of the ledger, changing nothing in `src/` | It reproduces W1's scenarios in Linux CI, and **a list of damaged copies of the program, one for each safeguard, is caught** | A fault lands on another read or write than the one named and the harness does not notice |
| W3 | Generated schedules; predictions and the campaign file, committed before any run | Every scenario says which of its results are already known | A prediction is changed after a run |
| W4 | The runs: at least 10 for each scenario, and one group with no placed fault | Each result is pass, fail, not exercised or not observable, and all are kept and counted | A discrepancy is explained by widening a prediction |
| W5 | An independent AI review, triage, minimal counterexamples, corpus entries, a report to the maintainer | Every discrepancy has one of the four kinds of ADR-0052 §7 | An agent's own review is counted as acceptance |

**T1 to T10 cannot be discoveries of the campaign, and neither is what held.** New would be: three programs at once at every pair of steps, faults that begin and end while the gateway runs, a clock that moves between two
steps, and chains of deploy, promote and rollback longer than three.

### What the last campaign taught

The review of Constellation's runs ([EXP-0112](../06-experiments/EXP-0112-constellation-campaign-triage.md)) found four weak points. This plan answers each:

- **The harness helped the program avoid its faults.** Here the stand-in server and the workspace may not depend on where a fault is placed.
- **Some safeguards were held by no test.** So the damaged copies are part of W2, before any prediction, and W2 names every safeguard that no copy covers.
- **One check had two rules, one for each commit.** Here a check has one rule. If a repair changes what is promised, that is a new check.
- **Equal runs are one result.** Ten runs of the same schedule count as one finding that repeated ten times.

### Rules that stay as they are

- **The affected repository repairs.** Chronos reports, and proposes no patch in the same change.
- **Research pins only.** The campaign file accepts nothing, and no acceptance or release pin is touched.
- **Three kinds of evidence:** the model is simulation, the harness is an implementation test on one host, and neither is an observation of production.
- **This campaign's own evidence does not grade itself.** IntelligenceOS may show it only in the simulation group or as evidence about its own tests, and nothing here changes what it accepts.
- Chronos starts no process and adds no dependency. The Java project does not change.

### Left out

- **How good a model is,** the statistics of evaluation and promotion, prices and speed.
- **Attacks.** Somebody who can write the ledger file or steal a key is in IntelligenceOS's threat model, not here.
- **Evaluation on ComputeMesh,** until the decisions on one machine are done.
- **The Studio, agents, MCP,** and the contracts that are still drafts.
- **AegisQ,** which "is not involved yet", in IntelligenceOS's own words.

## Alternatives

- **Repair and stop.** The report is useful alone, and most faults need only a small test in IntelligenceOS. But then nobody has searched the orders of events that the trials did not reach, and three programs at once are hard to test by hand.
- **A harness without a model.** Cheaper. But then no predictions are made beforehand, and the results fit no format that the regression corpus reads.
- **One large campaign over all engines together.** The directive's words "end-to-end orchestration" could mean this. It would need a cluster, a trainer and a model server at once, and a failure would be hard to place. The
  order of records between the engines is in this plan; their programs are not.
- **Wait for a release.** No date is set, and the repairs are easier before others depend on the behaviour.

## Consequences

- **The repairs are merged.** Of the request's 18 tests, 13 failed at `209ae9f` and five were guards that passed. With small trial repairs in a scratch copy, all 18 pass, and so do
  IntelligenceOS's own 150 tests. The two findings that depend on a race have tests that fail every time.
- Chronos gets a sixth real target, and Phase 3 of the directive is complete when it ends, except for AegisQ, which waits for its gate P0a and code.
- Everything runs on one machine without a graphics card. A trial takes milliseconds, apart from the five seconds of the gateway's refresh. W2 must say how it handles that wait without changing the program.
- W2 needs a pull request in IntelligenceOS. This session has write access there, and uses it only for its own branch.
- **A conflict of interest, stated openly:** the posture groups in IntelligenceOS were written by an agent working for Chronos, and so were the drafts 17 and 20. So for `w6` and `w9` the reviewer must be an agent that wrote neither side, and the record says so.
- **Seen in passing:** `docs/POSTURE_GROUPS.md` still says "not merged". It was merged on 2026-12-25.

## Questions for the owner

All six were answered on 2026-12-31 as recommended: "Accept the plan".

1. **Are these parts stable enough to model?** Recommended: yes. Their rules are documented, and the branch has rested since 2026-12-25.
2. **Should IntelligenceOS repair T1 to T10 before the model is built?** Recommended: yes, as with Constellation. Chronos writes the request with failing tests, for you to paste. For some, a sentence in the documents may be enough.
3. **May the faults be described in public before they are repaired?** Recommended: no. They stay in the private report until the repair is merged, and are then written into this ADR.
4. **Which commit?** Recommended: `209ae9f` as the first model, and the commit after the repairs as the second.
5. **May the harness go into IntelligenceOS as a draft pull request, in a folder of its own?** Recommended: yes. It is needed only from W2 on.
6. **Who reviews the campaign independently?** Recommended: an AI agent that wrote neither side, as [ADR-0071](0071-ai-review-counts.md) allows.

## Relationships

- Builds on [ADR-0052](0052-computemesh-real-system-differential.md) and [ADR-0066](0066-shared-reliability-infrastructure.md), and follows the form of
  [ADR-0070](0070-sandbox-authority-campaign.md), [ADR-0073](0073-neuralsurgeon-run-record-campaign.md) and [ADR-0075](0075-constellation-executor-campaign.md).
- IntelligenceOS's use of Chronos's evidence is [ADR-0045](0045-intelligenceos-reliability-engine.md) and [ADR-0050](0050-reliability-studio-and-envelopes.md). This ADR changes nothing there.
- It is the last item of the directive's Phase 3.

## AI assistance

Drafted by Claude Code, which also ran the trials. No other agent has reviewed it. The student should be able to explain why a check and the write that depends on it must be one step when several programs run, why a program that
cannot read its evidence has to choose between stopping and guessing, and why a ledger that never loses a record can still lead to a wrong decision.
