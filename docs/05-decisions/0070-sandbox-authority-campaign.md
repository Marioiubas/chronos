---
title: "ADR-0070 — Phase 3, second campaign: Sandbox's authority records; AegisQ deferred"
type: adr
status: accepted
created: 2026-12-24
updated: 2026-12-26
tags: [chronos]
---

# ADR-0070 — Phase 3, second campaign: Sandbox's authority records; AegisQ deferred

**Status: accepted** 2026-12-24 by the owner, with the recommended answer to each of the
[questions](#questions-for-the-owner). **S1 is done** ([below](#s1-the-model)), and Sandbox's
repair has been [tested on Linux](#the-repair-5b294e4). **S2 is built** ([below](#s2-the-harness)), **S3 is done** ([below](#s3-the-predictions)), and so are **S4** ([below](#s4-the-runs)) and **S5** ([below](#s5-what-came-of-it)). This ADR
covers the second item of Phase 3 in the owner's directive of 2026-12-20: "Sandbox and AegisQ: execution grants, revocation,
rerouting obligations, audit availability and policy consistency."

**In short:** Sandbox has the parts to test, AegisQ does not yet. The question for Sandbox is whether its audit log and what it
really does stay the same when a write fails or its daemon dies. Trials by hand already show four ways in which they do not.

## Context

### What was read

- **Sandbox** `main` at `b5bd38c9d4ff192a63aa691b94394acd7ed85af7` (2026-12-23), version 0.1.0, no tag seen. Read: the execution
  contract `broker.exec/v1`, its ADRs 050, 055, 057, 061, 063, 068 and 071, and the code for revocations, capabilities, approvals, fences,
  leases, the audit store and the session loop.
- **AegisQ** `dev/2.x` at `352b820c682b…` (2026-12-24): the plan for 2.0, the review gates, the integration proposal and the designs for its
  gateway and vault.

### Which parts are stable enough to model

The directive forbids models of "interfaces that have not been stabilized or reviewed".

| Part | State on 2026-12-24 | Model it now? |
|---|---|---|
| Sandbox: revocations, capabilities, fences, leases, audit rows, the bound policy identity | Built, tested, and written down in a versioned contract. The files were last changed on 2026-12-20 to 2026-12-22. **No review by a person was found** | Yes, if the owner accepts "written down and tested" as stabilized (question 1) |
| Sandbox: rerouting obligations (its ADR-058) | A proposal | No, until it is built and reviewed |
| AegisQ: gateway, vault, revocation, audit service | Designs. Its plan says "Nothing in it is built, and nothing in it has had human review". No gateway or vault code is allowed before gate P0a, which needs a named security reviewer and a named cryptographer. The `aegisq-gateway` repository is empty | No, until P0a is passed and there is code |
| AegisQ: the data-policy engine | Code marked experimental and unreviewed | No, until it is reviewed |

So three of the directive's five subjects are covered, policy consistency in part, and rerouting obligations not at all.

### What Sandbox does

One daemon per user, `brokerd`, starts each attempt in an OS sandbox and is asked to revoke, renew and stop. Three kinds of state matter:

- **The audit log**, a hash-chained SQLite database. Sandbox's rule I9 says that a decision is recorded before it takes effect.
- **Record files** for revocations, capabilities and fences. Each change writes a new file and renames it over the old one.
- **Memory**, for leases. They end with the daemon.

One change of authority therefore touches two places, and nothing makes the two writes one step.

### What a trial by hand showed

The broker was built from that commit (`cargo build --locked`, debug) and run on throwaway homes in this container (Linux x86_64, bubblewrap 0.9.0). The
attempts were real sandboxed processes. Faults were a small full disk, a second program holding the audit database's lock, and
`strace` failing or killing at one rename. **These are trials, not campaign evidence:** the scripts are not committed, and the
campaign must reproduce each result from a committed harness.

| | What was done | Result | Runs |
|---|---|---|---|
| T1 | The rename of the revocation file fails with "no space left" | The caller gets an error. The log says `session.revoked`. The attempt runs on and is reported `succeeded` | 3 of 3 |
| T2 | The daemon is killed at that rename | The caller gets an error. The log says `session.revoked`. The same attempt can be started again and succeeds | 3 of 3 |
| T3 | The audit log cannot be written while a lease is renewed | The caller gets an error, and the log has no `lease.renewed`. The lease is extended all the same: the attempt ran 16 to 17 s past the time it should have ended | 4 of 4 |
| T4 | The audit log cannot be written when an attempt ends | The caller gets `succeeded`. The log has no `session.stop` for it, and `broker audit verify` finds nothing wrong | 4 of 4 |
| T5 | The audit log cannot be written while an attempt is revoked | The revocation is refused with an error, and the attempt runs to its end | 1 |
| Controls | A revocation, a lease that is not renewed, a renewal and an ordinary end, all without faults | Each as the contract says | 1 or 2 each |

- **T1 contradicts Sandbox's own words.** Its ADR-063 says "no `succeeded` follows a `session.revoked` that covers it". That ADR
  closed the same gap for approvals, but not for revocations. Issuing, delegating and revoking a capability write in the same order; that was only read.
- **T3 can matter on two hosts.** A scheduler that believes the renewal failed may give the workload to another host after the old end. Then two
  attempts run. The overlap itself was not tried. A renewal whose reply is lost gives the same wrong belief, and no audit fault is needed for it.
- **T4 misses a promise.** The contract says that an attempt's evidence digest is on its `session.stop` row.
- **T5 follows the documented order.** But it means that a running attempt cannot be revoked while the log cannot be written. Whether that is
  intended is a question. So is whether an attempt could fill the disk itself; that was not tried.
- **In no trial did anything leave its sandbox**, and that was not what the trials tested.
- **Twelve runs are not counted.** My setup was wrong in them, and no attempt had started.

### The earlier drafts #3 and #5

[#3](https://github.com/Marioiubas/chronos/pull/3) models Sandbox's lifecycle and [#5](https://github.com/Marioiubas/chronos/pull/5) its fences and leases. Neither was accepted.

- **They were useful.** Sandbox's ADR-063 credits #3 with the races it fixed, and Sandbox replays eight of its predictions in its own tests. So the
  properties of #3 are known results and cannot be discoveries now.
- **They search every order of events within a small limit.** That is stronger than the generated schedules Chronos uses since.
- **They do not fit what came after.** They bring five formats of their own, their ADR numbers now belong to other decisions, and they read older commits. Their
  revocation is one step, so they cannot show T1 or T2.

## Decision

A campaign on Sandbox's authority records at that commit, with what ADR-0066 built and no new format. AegisQ gets no model.

### The model

A new target `sandbox` in `rust/src/target/`, with the model name `sandbox-authority-b5bd38c`.

- **Parts:** one host with one daemon, its audit log, its record files and its memory; one workload with up to three attempts; one
  scheduler; one operator. A second host only for leases.
- **A step is one write or one decision:** append a row, write a record file, rename it, wake the running attempts, extend a lease, start, end, answer
  the caller. The order of the steps is what the campaign varies.
- **Faults:** the daemon killed before or after any step; the audit log or the record files not writable for a while; a reply lost; a
  daemon paused; a clock set back or forward.
- **Whether a policy allows a request is an input**, not something the model decides. It only knows which policy version was checked and which one was used.

### What it checks

"Promised" means that Sandbox's own documents say it. Where they do not, a failure is a question for the maintainer first, not a defect.

| | Check | Promised? |
|---|---|---|
| `b1` | After a revocation reported as done, no attempt it covers starts or succeeds until it expires | Yes |
| `b2` | After a `session.revoked` row, no attempt it covers is reported `succeeded` until it expires | Yes, ADR-063 |
| `b3` | Every extension of a lease has its row | Yes, "every renewal is audited" |
| `b4` | A renewal reported as failed changes nothing | Not stated |
| `b5` | On one host, two fenced attempts of a workload never run at once, and an older fence never starts after a newer one | Yes, for 7 days |
| `b6` | A leased attempt ends when its lease does, by its host's clock | Yes |
| `b7` | While the audit log cannot be written, nothing starts and no authority is added | Yes, I2 and I9 |
| `b8` | Every attempt reported as `succeeded` has its `session.stop` row | Yes, by the contract's words on evidence |
| `b9` | An attempt bound to a policy identity runs only under it | Yes |
| `b10` | A running attempt can be revoked while the audit log cannot be written | Not stated; T5 says no |
| `b11` | A scheduler that follows the lease rule never has two attempts running on two hosts | Only if its belief about the lease is right |
| `b12` | After a revocation reported as done, no approval is granted to an attempt it covers | Yes, ADR-063 (added in S1) |
| `b13` | Every `approval.granted` row takes effect, unless the daemon dies | Yes, ADR-063 (added in S1) |
| `b14` | When an attempt's result is reported, nothing of it runs any more | Yes, ADR-063 (added in S1) |
| `b15` | No attempt starts while something an earlier daemon left still runs | Yes, ADR-063 (added in S1) |

Every check gets a negative control. The model must also show the old races of #3 again when Sandbox's ADR-063 fixes are switched off.

### Milestones

Each is finished and reported before the next. S1 and S3 change only Chronos.

| | Work | Done when | Shown wrong if |
|---|---|---|---|
| S1 | The model, the checks with controls, scenarios for T1 to T5 and for the old races | The model gives T1 to T5 as observed and breaks no check in the fault-free controls | It needs a rule that is not in the source to do so |
| S2 | A harness in Sandbox as a draft pull request, using the real `broker` and `brokerd` and changing nothing in `code/crates/` | It reproduces T1 to T4 in Linux CI and keeps every log, record file and exit status | A fault lands on another step than the one named and the harness does not notice |
| S3 | Generated schedules; predictions and the campaign file, committed before any run | Every scenario says which of its results are already known | A prediction is changed after a run |
| S4 | The runs: at least 10 for each scenario, and one group with no placed fault | Each result is pass, fail, not exercised or not observable, and all are kept | A discrepancy is explained by widening a prediction |
| S5 | Triage, minimal counterexamples, corpus entries, a report to the maintainer | Every discrepancy has one of the four kinds of ADR-0052 §7 | An agent's own review is counted as acceptance |

**T1 to T5 and the old races cannot be discoveries of the campaign.** New would be: capabilities, fences and starts at every step, a
clock that moves, lost replies, and `b9` and `b11`.

### S1: the model

Done 2026-12-24: [EXP-0079](../06-experiments/EXP-0079-sandbox-authority-model.md). The model gives T1 to T5 as observed, breaks no check in the fault-free controls, and
shows the old races of #3 and #5 again when Sandbox's repairs are off.

- **A sixth trial.** The model predicted that an attempt can succeed after its revocation was reported as done, without any fault: Sandbox looks for a
  revocation, then hashes the outputs, then answers. The real program did it in 3 of 3 runs. **T6 falls under the same rule as T1 to T5:** nothing is published.
- **`b1` was made more precise, before any campaign run.** It says "no attempt it covers starts". Sandbox's ADR-063 documents that an attempt that was already admitted may
  start and is then ended. So `b1` judges only starts that were requested after the revocation was reported as done. That is Sandbox's promise, not a weaker one.
- **Four checks were added,** `b12` to `b15`. The list had none for four of the old races. Nothing was removed.
- **Predictions that nobody has tried** are named so in the record. They are not findings.
- **The [private report](../06-experiments/sandbox-authority-private-report.md)** of answer 3 is written, for the owner only.

### The repair, `5b294e4`

Tested 2026-12-24: [EXP-0080](../06-experiments/EXP-0080-sandbox-repair-linux.md). Sandbox's session repaired T1, T2, T3, T4 and T6 in a local commit. All five hold on Linux.

- **The repaired commit is a second model name,** `sandbox-authority-5b294e4`. The first model, its scenarios and its data stay as they are.
- **`b16` was added for the second model only:** no attempt succeeds that was revoked while it was there, even if the revocation has run out. Sandbox promises this since its ADR-076.
- **T7 is new, and older than the repair:** a lease is overrun while the daemon's threads are busy or wait for the log. **T8** is a wrong count in `broker doctor`. Both fall under
  the same rule as T1 to T6: nothing is published. The [follow-up](../06-experiments/sandbox-authority-followup.md) for Sandbox's session is for the owner to pass on.
- **The owner decided on 2026-12-24:** T7 and T8 are repaired first. T5 becomes option B of Sandbox's ADR-076: the attempt is ended, but not called revoked, and the caller gets an
  error. Then the repair goes to Sandbox's GitHub repository as a pull request, and an AI that wrote neither side reviews it. This replaces "nothing public" of answer 3 from
  that moment on, not before.
- **The owner changed answer 5 the same day:** no human review is needed for this repair and this campaign, and an AI review counts as much. The reviewer is an AI agent that wrote
  neither side. Records say that an AI did it and never suggest a person. [ADR-0071](0071-ai-review-counts.md) makes this the rule for all repositories.
- **The [AI review](../06-experiments/ai-review-sandbox-authority.md) found three more** (2026-12-24), and all three were seen again on the real program. T9: an MCP call works on for 20 s after a
  revocation or a lease's end. T10: an approval is granted to an attempt whose revocation has run out; the repair itself breaks its promise there. T11: a caller that dies during the start leaves a
  session that never ends. T7 is wider than described: one waiting thread can stop the daemon.
  **The owner decided the same day** that all three are repaired in the same step as T5, T7 and T8. For T9, a revocation, a lease's end and a higher fence end MCP calls at once.
- **The second repair, `0c6b0cf`,** was tested the same day ([EXP-0081](../06-experiments/EXP-0081-sandbox-second-repair-linux.md)). T1 to T11 hold. T12, on Linux only, is older: the one
  thread that ends attempts can wait up to 2 seconds for one of them, and the others end late. The [AI review](../06-experiments/ai-review-sandbox-second-repair.md) calls the commit ready with corrections. It found T12 too, and
  T13 to T15. The [third request](../06-experiments/sandbox-authority-third-request.md) asks for these four, and the
  owner decided on 2026-12-25 that they are repaired before anything is published.
- **The third repair, `66b7442`,** was tested on 2026-12-25 ([EXP-0082](../06-experiments/EXP-0082-sandbox-third-repair-linux.md)). T1 to T15 hold. T16 is new: work that ends in the last second before
  its limit can be reported `timed_out`. The [AI review](../06-experiments/ai-review-sandbox-third-repair.md) found T16 too, and two older faults, T17 and T18. The
  [fourth request](../06-experiments/sandbox-authority-fourth-request.md) asks for these three, and the owner
  decided the same day that they are repaired before anything is published.
- **The fourth repair, `f70807d`,** was tested the same day ([EXP-0083](../06-experiments/EXP-0083-sandbox-fourth-repair-linux.md)). T1 to T18 hold. The [AI review](../06-experiments/ai-review-sandbox-fourth-repair.md) calls it
  ready with corrections, all small. The [fifth request](../06-experiments/sandbox-authority-fifth-request.md) asks for them and then for the draft pull request. The owner decided on 2026-12-25 that
  the draft is published after these corrections, without another private round. It is not merged without the owner.
- **The repairs are public** as the draft [Sandbox pull request 27](https://github.com/Marioiubas/sandbox/pull/27), head `6ef747d` ([EXP-0084](../06-experiments/EXP-0084-sandbox-draft-pull-request-linux.md)). Its CI is green. The
  [AI review](../06-experiments/ai-review-sandbox-draft-pull-request.md) asks for one more small step ([sixth request](../06-experiments/sandbox-authority-sixth-request.md)). That step is `a207ee2`; it holds on Linux.
  The pull request was merged on 2026-12-25 from the owner's account: `main` is at `4ede5de`. The [AI review](../06-experiments/ai-review-sandbox-last-commit.md) of that step came after the merge: good with
  corrections. **For the third model:** a session given up after 10 s never gets its end row, so the model must not promise one there.
- **Three rules of the checker were made more precise,** before any campaign run. They judged by a guess where the trace does not say. Each has a control.

### The merged version, `4ede5de`

Added 2026-12-25. The third model, `sandbox-authority-4ede5de`, is for Sandbox's merged `main` ([EXP-0085](../06-experiments/EXP-0085-sandbox-merged-model.md)). The two earlier ones stay.

- **`b17` to `b23` were added for it only.** An attempt that is over gets no approval, is ended soon with its MCP server, does not succeed, has its row, and is read no further; and only a revocation on record is claimed.
- **T5 is option B**, so `b10` still fails there by the owner's decision.
- **Three faults of the merged version:** T19, a refused attempt's MCP server works on; T20, a revocation waits for its state file; T21, a grant on record that failed. The real program shows all three. **The owner decided on
  2026-12-25 that they are repaired before S2,** and on 2026-12-26 that the repair is published as a draft: Sandbox pull request 33. It holds on Linux
  ([EXP-0086](../06-experiments/EXP-0086-sandbox-fifth-repair-linux.md)).
- **Proposed repairs are in the model as a third group.** No commit has them and no scenario can name them. They serve the search: with them, nothing else may fail.
- **The first version was wrong** in two orders of steps, and an [AI review](../06-experiments/ai-review-sandbox-merged-model.md) found it. A trial that does not show a fault says little until it is known that it could.

### The repair of T19 to T21, `169912a`

Added 2026-12-26. The fourth model, `sandbox-authority-169912a`, is for the draft Sandbox pull request 33 ([EXP-0087](../06-experiments/EXP-0087-sandbox-row-on-model.md)). The three earlier ones stay.

- **A revocation counts by its term, and a fence once it is told.** The checks judge this model by that, and the older ones as before.
- **`b24` and `b25` were added for it only.** Nothing that is over is launched, and no revocation waits for a file.
- **Nothing was found.** The moment between the last question and the launch is a limit of Sandbox and of the model.
- If the branch gets another commit before it is merged, that commit is tested, and gets a model of its own only if these steps change.

### A revocation is told of once, `5cf2305`

Added 2026-12-26. The fifth model, `sandbox-authority-5cf2305`, is for Sandbox's `main` after the campaign ([EXP-0092](../06-experiments/EXP-0092-sandbox-once-model.md)). The four earlier ones stay.

- **Two more steps:** a start watches before it is admitted, and a revocation is told of right after its row.
- **`b26` was added for it only:** admission alone decides about an attempt that comes in after the telling.
- **Nothing was found,** and the change does on the real program what the model says.

### S2: the harness

**Built 2026-12-26,** on the owner's yes, as the draft [Sandbox pull request 34](https://github.com/Marioiubas/sandbox/pull/34) ([EXP-0088](../06-experiments/EXP-0088-sandbox-authority-harness.md)). It changes nothing in `code/crates/`. Merged on the owner's word on 2026-12-26, as `5cf2305`.

| Asked for | What there is |
|---|---|
| T1 to T4 in Linux CI, and T6 | GitHub's machines and this container show the same: T1 to T6 at `b5bd38c`, T19 and T20 at `4ede5de`. None of them at `169912a`, except that T5 is reported as failed there too, as decided |
| Every log, record file and exit status is kept | In the workflow's artifacts, for 30 days. The observation files are in Chronos |
| Wrong if a fault strikes at another step unnoticed | **An [AI review](../06-experiments/ai-review-sandbox-harness.md) could bring that about, twice,** with scenarios that were not committed. Each way is closed or stated as a limit |

T21 is not in it: it happens at a step that is no system call. All scenarios were known, so this tests the harness and not the model.

**What S3 has to respect:** in the model steps take time, in the real program next to none. A scenario has to leave room between its steps, and its prediction should be the same when steps take longer or shorter.

### S3: the predictions

**Done 2026-12-26,** on the owner's yes ([EXP-0089](../06-experiments/EXP-0089-sandbox-predictions.md)). None of the scenarios has run on the real program.

| Asked for | What there is |
|---|---|
| Generated schedules | Ten spaces, 48,497 simulated runs. A rule chose 46 scenarios, and a test repeats it |
| Every scenario says what is already known | Each says which checks should fail, and in which trial that was seen before or that it is new. Three are new, all at the older commits |
| Room between steps, and a prediction that does not depend on their speed | Part of the rule, with 1,000 seeds, faster steps, and every event earlier and later |
| Wrong if a prediction is changed after a run | They are committed. **A first set was withdrawn before any run,** after an [AI review](../06-experiments/ai-review-sandbox-predictions.md) found eight scenarios that could give no fair result |

- **S3 was to change only Chronos.** One line in the harness was needed as well (Sandbox `447138d`), so that `chronos campaign` finds the daemon's digest. It was left over from S2.
- **A clock that moves and lost replies are not in it,** though this ADR hoped for them: the harness cannot make them. `b9` can only hold, and `b11` is not exercised.
- **S4's runs have to be GitHub's,** because only its builds have the pinned digests.

### S4: the runs

**Done 2026-12-26,** on the owner's yes ([EXP-0090](../06-experiments/EXP-0090-sandbox-campaign-runs.md)). 1,320 runs on GitHub, all of them counted, and **no discrepancy.**

| Asked for | What there is |
|---|---|
| At least ten runs of each scenario | Ten |
| A group with no placed fault | Ten scenarios, 300 runs. No check failed |
| Each result is pass, fail, not exercised or not observable, and all are kept | Every observation is in Chronos, and every log is in GitHub's artifacts for 90 days |
| Wrong if a discrepancy is explained by widening a prediction | There was none, and no prediction changed. A test compares all runs with all predictions again |

- **The three new predicted failures came true** at the older commits, and are gone at `169912a`.

### S5: what came of it

**Done 2026-12-26,** on the owner's yes ([EXP-0091](../06-experiments/EXP-0091-sandbox-campaign-triage.md)).

| Asked for | What there is |
|---|---|
| Every discrepancy has one of the four kinds | There was no discrepancy. The three new failures are kind 4, real defects, and repaired |
| Minimal counterexamples, corpus entries | `SB-1` to `SB-3`, each with a version that fails and one that does not |
| A report to the maintainer | [Here](../06-experiments/sandbox-authority-report.md), and in short in Sandbox pull request 34 |
| Wrong if an agent's own review is counted as acceptance | Another agent reviewed the runs ([record](../06-experiments/ai-review-sandbox-campaign-runs.md)). The maintainer has not, and nothing here is an acceptance |

- **The review corrected S4's record:** the agreement is real and proves less than it said. Two checks had never been at risk. One of them, `b25`, has been tested since.
- **The Sandbox half of this ADR is finished.** AegisQ still waits for what is named below.

### What happens to #3 and #5

- They are not merged, and their formats are not adopted.
- Their branches stay, because Sandbox's tests name commit `e9cbd0c` as the source of their predictions.
- When S1 shows their old races again, both pull requests are closed as replaced by this ADR.
- The search of every order is not carried over. If S3's coverage leaves a gap that matters, adding such a search to the shared tools gets its own ADR.

### What starts the work on AegisQ

Both must be true: gate P0a is passed by the named people, and the gateway or vault has code at a commit. Then an ADR of its own is written. Its questions can
already be taken from AegisQ's proposal, which is not approved: an authority that does not answer counts as a refusal; the strictest answer wins; a retry or
reroute gets no permission from the first attempt and keeps the first destination's obligations; a failed audit write is a refusal.

### Rules that stay as they are

- **The affected repository repairs.** Chronos reports, and proposes no patch in the same change.
- **Research pins only.** The campaign file accepts nothing. Alpha 001 and ComputeMesh's own Sandbox pin (`1893840`) stay as they are.
- **Three kinds of evidence:** the model is simulation, the harness is an implementation test on one host, and neither is an observation of production.
- **No review gate is passed by this**, neither Sandbox's external review nor any of AegisQ's.
- **This changes [ADR-0045](0045-intelligenceos-reliability-engine.md) §6 for Sandbox only.** There, Sandbox and AegisQ scenarios are questions for their owners. For AegisQ that stays.
- Chronos starts no process and adds no dependency. The Java project does not change.

### Left out

- **The sandbox itself:** whether a process can leave it, the network proxy, credentials. That is a security review.
- **Cryptography**, and an attacker who rewrites the audit log.
- **Power loss.** The record files are synced, but no sync of their directory after the rename was seen. A test host cannot cut power faithfully.
- **Effects outside the host.** Sandbox says that an attempt's request may already be on its way when it is ended.
- **macOS** at first, because the faults are placed with Linux tools.

## Alternatives

- **Report T1 to T4 and build no model.** This is the cheapest path. The report should be written anyway (question 3). Alone it leaves
  capabilities, fences, clocks and two hosts untested.
- **Accept #3 and #5 and extend them.** Their search is stronger. But it would keep a second set of formats, which ADR-0066 decided against, and
  their steps are too coarse for what the trials found.
- **Wait for Sandbox's external review.** Safer for the pin. But a reviewer gains from having these results, and no date is set.
- **Model AegisQ's designs now.** Forbidden by the directive, and it would test our reading of a document.
- **Go on to NeuralSurgeon.** The directive puts Sandbox first, and the trials show that there is something to find.

## Consequences

- Chronos gets a third real target, where the state is spread over a log, files and memory.
- **A container can run it.** Sandbox's own CI already runs its sandbox on Ubuntu, so S2 should need no new kind of machine.
- S2 needed write access to Sandbox. The owner gave it on 2026-12-26.
- A fault placed by a tool shows that something *can* happen, not how often.
- If Sandbox repairs T1 to T4 first, the pin stays, and the repaired commit becomes a second model name.

## Questions for the owner

**Answered 2026-12-24: the owner accepted the recommendation in each.**

1. **Are Sandbox's revocations, fences and leases stable enough to model, although no person has reviewed them?** Recommended: yes. They are in a versioned
   contract with tests, and the pin is a research pin.
2. **May AegisQ and rerouting obligations wait, as described?** Recommended: yes.
3. **How should T1 to T4 reach Sandbox's maintainer?** Sandbox is a public repository and a security boundary, and no security policy
   file with a private address was found in it. Recommended: a private report to you now, and nothing public until you have decided about the repair.
   S2's draft pull request would wait for that.
4. **May #3 and #5 be closed once S1 shows their races again, with their branches kept?** Recommended: yes.
5. **Who reviews the campaign independently?** Recommended: a person who wrote neither side. CodeProof may verify the evidence files here, since it is not
   the system under test, but that does not replace the person.
   **Changed 2026-12-24 by the owner:** an AI agent that wrote neither side, instead of a person ([above](#the-repair-5b294e4)).

## Relationships

- Builds on [ADR-0052](0052-computemesh-real-system-differential.md) and [ADR-0066](0066-shared-reliability-infrastructure.md), and follows
  the form of [ADR-0069](0069-codeproof-log-campaign.md). It answers question 3 of ADR-0066.
- After it, in the directive's order: NeuralSurgeon, Constellation, IntelligenceOS.

## AI assistance

Drafted by Claude Code, which also ran the trials. The student should be able to explain why writing a log row first and the state second still leaves
a gap, why the opposite order leaves another one, and why a caller who gets an error does not know whether the change happened.
