---
title: "ADR-0069 — Phase 3, first campaign: CodeProof's transparency log"
type: adr
status: accepted
created: 2026-12-23
updated: 2026-12-24
tags: [chronos]
---

# ADR-0069 — Phase 3, first campaign: CodeProof's transparency log

**Status: accepted 2026-12-23 by the owner, with the recommended answers** to the
[questions](#questions-for-the-owner). **L1 to L5 are done**; the last results are [L4](#l4-the-runs) and [L5](#l5-the-triage). Nothing is accepted: the maintainer's answers and an
independent review are outstanding. It covers the first item of Phase 3 in the owner's directive of 2026-12-20:
"CodeProof: evidence integrity, provenance, freshness and gate consistency."

## Context

### Two roles that must stay apart

CodeProof already reads Chronos's acceptance reports ([ADR-0048](0048-codeproof-acceptance-reports.md)). Here it is the
system under test. So one usual step does not work: **CodeProof cannot independently verify a campaign about CodeProof.**
A reviewer who wrote neither side has to.

### What was read

CodeProof `main` at `17f32201b9972f4e4c2ec7331f5786f0f3831b12` (2026-12-23), which calls itself 1.0.0-rc.5. The newest
tag is `v0.36.0`; no release candidate is tagged. Read: `src/accept/translog.rs` in full, the parts of
`src/accept_cli.rs` that use the log, and what the operations guide, threat model and security review say about it. The
gate's rules and the evidence grading were read only in the documents and the changelog.

### Which parts are stable enough to model

The directive forbids models of "interfaces that have not been stabilized or reviewed".

| Part | State on 2026-12-23 | Model it now? |
|---|---|---|
| Transparency log: entries, lock, append, verification | Entry schema frozen by a snapshot test. Between 0.36.0 and rc.5 the file changed by 16 added and 9 removed lines, none of them a rule | Yes |
| What the gate takes from the log: revoked keys, layer serial floors | Documented, with tests for one gate at a time | Yes, only as far as the log decides it |
| Freshness of evidence, strict acceptance, policy layers | `gate.rs` changed by about 900 lines since 0.36.0. The audit of rc.4 found 17 high-severity defects, and rc.5 has not been audited | No, after 1.0.0 |

The log is also where Chronos fits best: several writers, a lock, crashes and a clock. It covers integrity, provenance
and part of gate consistency. **It does not cover freshness.** That needs a second ADR.

### What the log does

An append takes the lock file, reads and verifies every entry, refuses a record that relies on a revoked key, writes the
entry, writes the newline, syncs the file, and removes the lock. The hash chain shows an edit, a removal or a
reordering. A waiting writer takes over a lock when its holder ran on the same host and has exited.

### What a trial by hand showed

rc.5 was built from that commit with `cargo build --release --locked` and run on throwaway logs in a scratch directory
(Linux x86_64). Faults were placed with `strace` and a preloaded clock. **These are trials, not campaign evidence:** the
scripts are not committed, and the campaign must reproduce each result from a committed harness.

| | What was done | Result | Runs |
|---|---|---|---|
| T1 | One append while the clock reads 60 s earlier than at the last entry | It succeeds (exit 0). From then on the log is `INVALID` and every append is refused (exit 2) | 5 of 5; once with 1 s |
| T2 | A writer killed after writing the entry and before the newline | The log still verifies. The next append succeeds, on the same line. From then on the log cannot be read | 5 of 5 |
| T3 | Half an entry left at the end (made by cutting the file) | The log cannot be read or appended to. No command repairs it | 1 |
| T4 | Two writers take over the same dead writer's lock, one of them held for 1.5 s before removing it | It removes the other's *live* lock. Both appends report success as entry 1. The log is `INVALID` | 5 of 5 |
| T5 | An empty or unreadable lock file | Every writer stops with a clear error | 1 each |
| Control | Two ordinary appends; two writers with the same delays and no dead lock; two takeovers without delays | The log verifies | 1 each |

- **No gate was opened.** After T1 the next `gate --log` stopped with exit 2, and so did a gate that could not
  take the lock. It fails closed. The harm is a lost audit trail and blocked releases until somebody edits the log by hand.
- **T4 is known.** The threat model says two takeovers at once "can both proceed (not reproduced in 300 trials)". With
  a delay in the right place it reproduces every time. How likely it is without one is not known.
- **T5 is documented:** a lock that cannot be read is never broken. **T1 to T3 were not found** in CodeProof's documents,
  audits or tests. That is a search, not proof.
- **One suspicion was read and not run.** An append checks revoked keys again under the lock, but not the layer serial
  floors. Two gates at once might log an older policy layer after a newer one.

## Decision

A campaign on the log at that commit, using what ADR-0066 built, and no new format.

### The model

A new target `codeproof` in `rust/src/target/`, with the model name `codeproof-log-1.0.0-rc.5`.

- **Parts:** one log file, one lock file, one to three writers, one wall clock per writer.
- **A step is one operation on a file**, not a length of time: create the lock, write its text, read the log, write the
  entry, write the newline, sync, read the lock again, remove it. The order of the steps is what the campaign varies.
- **Faults:** a writer killed before or after any step; a writer paused at any step; a clock set back or forward.
- **Records** are decisions, approvals and revocations, reduced to the key they rely on and the layer serial they carry.
- **Hashes are assumed to work.** The model says that two entries have the same parent, not what the digest is.

### What it checks

"Promised" means that CodeProof's own documents say it. Where they do not, a failure is a question for the
maintainer first, not a defect.

| | Check | Promised? |
|---|---|---|
| `l1` | An append that reported success is in the log, whole and once, whatever happens later | Implied: "append each decision" |
| `l2` | Two writers never hold the lock at once, and a live writer's lock is never removed | Yes, with the known exception of T4 |
| `l3` | A log that verified still verifies after an append that reported success | Not stated |
| `l4` | After a writer is killed, the next writer can append without repair by hand | Not stated |
| `l5` | No record that relies on a revoked key comes after the revocation | Yes |
| `l6` | A gate that cannot log its decision never exits 0 or 3 | Not stated for `--log`; seen in the trial |
| `l7` | No logged decision uses a layer serial below one logged earlier for that layer and key | Yes, for one gate at a time |

Every check gets a negative control (ADR-0066 P1).

### Milestones

Each is finished and reported before the next. Only L1 and L3 happen in Chronos alone.

| | Work | Done when | Shown wrong if |
|---|---|---|---|
| L1 | The model, seven checks with controls, scenarios for T1 to T5, revocation and floors | The model gives T1, T2, T4 and T5 as observed, and breaks no check in the three controls | It needs a rule that is not in the source to do so |
| L2 | A harness in CodeProof as a draft pull request, using the real binary and changing nothing in `src/` | It reproduces T1, T2 and T4 in Linux CI and keeps every log, trace and exit status | A pause or a kill lands on another step than the one named and the harness does not notice |
| L3 | Generated schedules in the model; predictions and the campaign file, committed before any run | Every scenario says which of its results the trials already showed | A prediction is changed after a run |
| L4 | The runs: at least 10 for each scenario, and one group without any delay | Each result is pass, fail, not exercised or not observable, and all are kept | A discrepancy is explained by widening a prediction |
| L5 | Triage, minimal counterexamples, corpus entries, a report to the maintainer | Every discrepancy has one of the four kinds of ADR-0052 §7 | An agent's own review is counted as acceptance |

**T1 to T5 cannot be discoveries of the campaign**, because their results are known. They test the model and the harness.
New are `l5` and `l7` with two gates, three writers, and a kill at every step.

### Rules that stay as they are

- **The affected repository repairs.** Chronos reports and proposes no patch in the same change.
- **Research pins only.** The campaign file accepts nothing and names no Alpha 001 or release pin as its own.
- **Three kinds of evidence:** the model is simulation, the harness is an implementation test on one host, and
  neither is an observation of production.
- **A failing regression test stays visible** in its draft pull request. CI keeps the files for 30 days, 90 for a
  milestone, and counterexamples are archived separately.
- Chronos starts no process and adds no dependency. The Java project does not change.

### Left out

- **A failed write or sync** (added after the [AI review](../06-experiments/ai-review-codeproof-log.md)): an append can exit 2 with its entry, or half of it, in the log.
- **Cryptography:** signatures, keys, signers, whether SHA-256 holds. That is a security review.
- **An attacker who rewrites the log,** and what checkpoints and witnesses detect. CodeProof states those limits.
- **Power loss.** The file is synced, but no sync of its directory was seen. A test host cannot cut power faithfully, so nothing is claimed.
- **Network file systems and several hosts.** CodeProof forbids them for one log.
- **Analyzers, isolated execution, packs, importers and AegisQ's gates.**

## L1: the model

Done 2026-12-23 (`5c917f5`, [EXP-0074](../06-experiments/EXP-0074-codeproof-log-model.md)). The model gives T1 to T5 as the
trials did, breaks no check in the three controls, and uses only rules read in the source. The text above is
unchanged. Building it showed four things:

- **Eight checks, not seven.** `l7` was two statements. That a gate refuses a serial below one it could read is
  promised in CodeProof's operations guide, and is `l7`. What happens when two gates run at once is not
  stated, and is `l7b`, a question. An append that is no gate does not look at serials, so neither check judges it.
- **Kills alone make T3 and T5.** The trials cut a file and wrote a lock by hand. In the model a writer is killed halfway
  through its entry, or before its lock has text. That a real kill can stop halfway through one write is an assumption.
- **`l1`, `l2`, `l5` and `l7` decide the verdict. `l3`, `l4`, `l6` and `l7b` are reported only**, because CodeProof does not state them.
- **The model predicts three failures that nobody has tried:** a gate that exits 0 although its decision is no readable entry, a
  record that relies on a key revoked during a double takeover, and an older policy layer logged after a newer one.

## L3: the predictions

Done 2026-12-23, before L2, on the owner's word ([EXP-0075](../06-experiments/EXP-0075-codeproof-log-predictions.md)).

- **30,567 generated runs** kill and pause writers at every step. They show no new cause of failure.
- **33 scenarios with predictions are committed before any run.** Each says what the trials already showed. 20 are not tried. The group
  without delays has three scenarios.
- **`l3` was wrong and is corrected.** It blamed an append for damage another writer did before the append had exited. No prediction had used it.
- **The [campaign file](../../rust/campaigns/codeproof-1.0.0-rc.5-log.json) came after L2**, because it names the harness's commit and the binary's digest. Written 2026-12-24, before any run
  of the campaign: 33 scenarios, 10 runs each, on Linux. The harness is at `654e710`, which holds all 33 scenarios.
- **CI built the same binary twice**, `ddb009e0…`. It differs from the one built elsewhere, so only CI's runs can count.
- **A rehearsal found a gap.** `campaign` compares an archive's digest, and the harness wrote none. A commit has no release archive, so both now name the
  tar of the commit's files. The ten known scenarios, run three times in CI, then pass through `campaign` as `agrees`.

## L2: the harness

Done 2026-12-23 ([EXP-0076](../06-experiments/EXP-0076-codeproof-log-harness.md)), as draft
[codeproof#63](https://github.com/Marioiubas/codeproof/pull/63). It changes nothing in `src/`.

- **The private report was dropped by the owner**, who owns CodeProof too, on 2026-12-23: "Start L2 with public PR". This replaces the
  answer to question 2. T1 to T5 are now public. The [report](../06-experiments/codeproof-log-private-report.md) was never sent.
- **A library places the faults, not `strace`.** `strace` strikes at the n-th call of a kind, and how often a waiting writer tries the lock is not known
  beforehand. A small library loaded into each process knows the step by its file and its content.
- **`strace` became the witness.** It watches every process a fault can strike, and the harness reads the steps from its record a second
  time. A run counts only if both agree. This answers "shown wrong if": faults that strike elsewhere on purpose are all noticed.
- **T1, T2 and T4 are reproduced in Linux CI**, and T3, T5 and two controls with them. Every verdict is as predicted. That is no new evidence for
  the model, which was built from these trials.
- **Nothing untried has run.** The harness refuses such a scenario unless told otherwise.

## L4: the runs

Done 2026-12-24, on the owner's word ([EXP-0077](../06-experiments/EXP-0077-codeproof-log-campaign.md)).

- **330 of 330 runs count, and no verdict differs from its prediction.** 5,280 verdicts: 3,868 agree, 242 reproduce a predicted failure, 1,170 were not
  exercised, none was not observable. All are kept, and no prediction was changed.
- **`l5`, `l6` and `l7b` now fail on the real program too**, in scenarios that no trial had tried. `l7` never failed and was never predicted to.
- **Without any added delay one log was damaged**, in 1 of 10 runs of `no-delay-takeovers`. That is no rate.
- **There is no discrepancy to explain, so L5 is about the reproduced failures**: which of them CodeProof intends.

## L5: the triage

Done 2026-12-24, on the owner's word ([EXP-0078](../06-experiments/EXP-0078-codeproof-log-triage.md)).

- **No discrepancy needed a kind.** The failures have five causes. Two are proposed as kind 4 of ADR-0052 §7 and are in the corpus: `CPL-1`, two writers
  taking over one dead lock, and `CPL-2`, a missing newline that nobody notices.
- **Three causes are questions**, because only checks of Chronos's own expectations fail: a clock set back, serials not checked again under the lock, and half an
  entry. They join the corpus if the maintainer calls them defects.
- **`CPL-1` needs no added delay.** 17 of 1,500 trials of the unchanged program damaged the log.
- **Seven minimal scenarios.** Five were confirmed on the real program, 10 of 10 runs each. The harness could not judge the other two, an error of the
  harness (kind 2). Their 40 runs are inconclusive and count for nothing.
- **The [report to the maintainer](../06-experiments/codeproof-log-report.md) is [posted on codeproof#63](https://github.com/Marioiubas/codeproof/pull/63#issuecomment-8028481669)** on the owner's word, 2026-12-24.
  This triage is an agent's proposal, not an acceptance.

**Advice from the CodeProof session, 2026-12-24.** The owner asked for it. Another Claude session answered, so it is neither the maintainer's decision nor an
independent review. It checked the findings against rc.7 (`b8917d5`), where `translog.rs` is still that of the pin.

| Cause | Its view | What it did |
|---|---|---|
| 1, double takeover | Defect, medium | 0 of 300 trials there; agrees from the code |
| 2, missing newline | Defect, medium | Reproduced |
| 3, clock set back | Defect, medium; the remedy is open, because a refusal alone blocks a log whose last entry is far in the future | Reproduced |
| 4, older layer | Gap against the documented rule, low to medium | Read in the code |
| 5, half entry | Refusing is right; document the repair | Reproduced |

- **Two repairs by hand work**, repeated here with the build of the pin: put the missing newline back between two joined entries, or remove only the incomplete last line.
  Both logs were `VALID` afterwards and accepted appends.
- **It advises** to correct CodeProof's documents in rc.7 and to fix 1 to 4 in the next candidate, before 1.0, with the regression tests in the same change. So Chronos opens no
  draft with failing tests. The scenarios of the harness then check the fix from outside.

**The owner's decision, 2026-12-24:** CodeProof fixes causes 1 to 4 in rc.8 and corrects only its documents in rc.7. The CodeProof session has been told.

- **Causes 3 and 4 will join the corpus with the next model, not now.** An entry's check has to be an invariant. `l3` and `l7b` are hypotheses under the name
  `codeproof-log-1.0.0-rc.5`, and what that name means is fixed. The model of the fixed version can make them invariants.
- **The next campaign waits for the fix.** It needs the fixed commit, a new model name, an adapted harness if the order of file operations changes, and a new
  campaign file before its runs.

## Alternatives

- **Report T1 to T4 and build no model.** This is the cheapest path, and the trials needed no model. It should happen
  anyway (question 2). Alone it leaves `l5` and `l7`, the other orders of steps and any regression evidence untested.
- **Wait for 1.0.0.** Safer for the pin. But the log has been stable since 0.36.0, and a defect found
  before 1.0.0 is cheaper to fix. A fix that changes the frozen entry schema would restart CodeProof's two-week soak.
- **Pin `v0.36.0`.** It is a release, but its maintainer has moved on, and the log's rules are the same.
- **Begin with freshness and the gate.** It is closer to the directive's words, but those rules changed in every
  candidate. The model would be out of date before its first run.
- **Test the log without Chronos, with random kills.** CodeProof's 300 trials of T4 show how rarely chance finds it.

## Consequences

- Chronos gets its first real target besides ComputeMesh, and the first where steps are not time. If the shared
  formats cannot say that, a new version of them is proposed first. There is no CodeProof format.
- **Linux only at first.** `strace` places the faults. macOS has no equal, so it would get only the clock and cut-file cases.
- **The clock needs a build that loads the C library.** CodeProof's Linux releases include a static one, where the
  preloaded clock does not work. The harness builds from the pinned commit, and says so.
- The pin is a commit on a branch that moves daily. If the log's rules change, the campaign stops and gets a new model name.
- One host with placed delays shows that something *can* happen, not how often it does.

## Questions for the owner

**All five were accepted as recommended on 2026-12-23.**

1. **Is the log the right first part, with freshness and the gate in a second ADR after 1.0.0?** Recommended: yes.
2. **How should T1 to T4 reach CodeProof's maintainer?** CodeProof is public, and its policy asks for private
   reports of a log rewrite. Recommended: a private report now, before the campaign, and no public
   issue or pull request about them until the maintainer agrees. L2's draft pull request would then wait for that.
3. **May the pin be the commit `17f3220`, since no candidate is tagged?** Recommended: yes, as a research pin, moved to
   1.0.0 under a new name when it exists.
4. **Who reviews the campaign independently?** Recommended: a person who wrote neither side. CodeProof's own verdict
   may be attached, marked as not independent.
5. **May L1 start before the others are settled?** Recommended: yes. It changes only Chronos's branch. L2 needs write
   access to CodeProof, which this session does not have, and would be asked for separately.
   **Changed 2026-12-24 by the owner:** an AI agent that wrote neither side is enough ([ADR-0071](0071-ai-review-counts.md)).

## Relationships

- Builds on [ADR-0048](0048-codeproof-acceptance-reports.md), [ADR-0052](0052-computemesh-real-system-differential.md)
  and [ADR-0066](0066-shared-reliability-infrastructure.md). It replaces none of them.
- After it, in the directive's order: Sandbox and AegisQ, NeuralSurgeon, Constellation, IntelligenceOS.

## AI assistance

Drafted by Claude Code, which also ran the trials. The student should be able to explain why a file lock that is
checked and then removed is not atomic, why a hash chain detects damage but does not prevent it, and why CodeProof
cannot be its own independent reviewer.
