---
title: "ADR-0075 — Phase 3, fourth campaign: Constellation's executor"
type: adr
status: accepted
created: 2026-12-29
updated: 2026-12-31
tags: [chronos]
---

# ADR-0075 — Phase 3, fourth campaign: Constellation's executor

**Status: accepted 2026-12-29,** with the recommended answers to the [questions](#questions-for-the-owner). The repair request came first, and the repairs hold on Linux
([EXP-0106](../06-experiments/EXP-0106-constellation-repair-linux.md), [EXP-0107](../06-experiments/EXP-0107-constellation-t6-linux.md)). The ADR covers the fourth item of
Phase 3 in the owner's directive of 2026-12-20: "Constellation: resource exhaustion, device failure, synchronization and transfer interruption."

**In short:** Constellation spreads one calculation over several devices, and goes on when a device fails. Trials by hand found this part to be strong: in about 47,000 random
schedules no result was wrong and no memory was touched too early. They found five small faults, none of them urgent.
**Added 2026-12-30:** Constellation then found one that these trials had missed. If waiting itself reports too little memory, memory was freed while in use. It is repaired. The plan is a small campaign on the part that
recovers from failures. It leaves out everything about speed and cost.

## Context

### What was read

- **`main` holds only Phase 0,** the frozen research. The program that runs on devices, the runtime, is on the branch `runtime-rust` at
  `0a79ab6d9687f99741bb6ffa5a01f73dfde3a4a3` (2026-12-25). No branch with it is merged.
- **A newer branch, `v0-reconcile-2026-12-25`, was at `687a91e951ca8a50a8eec40b7bfce8583c09b81e`** and still moves. The core and the CPU backend are the same there, byte for byte.
- Read in the core: the executor, the memory planner, the residual graph, the runtime and fault injection. Read as well: the CPU backend, the task for ComputeMesh, and the
  documents on architecture, status, research tracks and interfaces.

Noetform's platform documents still describe Constellation as a design without a bench. The runtime is newer than they are.

### Which parts are stable enough to model

The directive forbids models of "interfaces that have not been stabilized or reviewed". No part of the runtime has been reviewed independently, as its own documents say. But the owner
froze its scope at v0.1 on 2026-12-20, and its rules for failures are written down.

| Part | State on 2026-12-29 | Model it now? |
|---|---|---|
| The executor: faults, quarantine, recovery, late results | Frozen at v0.1, documented (`ARCHITECTURE.md` §10), tested | Yes |
| Memory slots and the waits that protect them | The same (§9) | Yes |
| The files of a ComputeMesh task (`result.json`, `report.txt`) | Documented (§12) | Yes, what they say and when |
| Costs, placement and admission | Under study; its documents call the cost model "the weak point" | No |
| The table for simulators (`sim_calibration_table/v1`) | A draft | No |
| The backends for GPUs | Metal ran on one Mac; CUDA, HIP, Level Zero, Vulkan and D3D12 never ran on hardware | No |
| Phase 0, its gates G1 and G2, and the draft on residency (ADR-04) | Frozen, or not built | No |

**An older rule has to be read with care.** `CHRONOS_STARTUP_INTEGRATION.md` §6 says about Constellation: "No model is built until calibration data exists." It speaks of the costs of
execution and transfer. The model proposed here has no costs and no times, only an order of steps. Whether the rule allows that is question 1.

### What the executor does

One thread runs a plan. For each device it reserves memory, copies inputs in, submits calculations to the device's queue, waits, and copies results out. A copy between two devices goes through
the host.

- **A device error, a failed calculation or a timeout** puts the device in quarantine until somebody restores it. The executor abandons its work, saves what the other devices hold, and plans the rest anew without it.
- **Too little memory** excludes the device for the rest of that run only.
- **Work that comes back late** is recognised by an old number and is never used. Its memory is kept until then.

### What a trial by hand showed

The core at `687a91e` was run on Linux x86_64 with a scripted device. It does its work as late as the contract allows, and notes each use of memory that is not safe yet. The graphs had 2 to 9 small operations
on two or three devices. **These are trials, not campaign evidence:** the scripts are not committed, and the campaign must reproduce each result from a committed harness.

| | What was done | Result | Runs |
|---|---|---|---|
| T1 | A device refuses a calculation, or fails to be read, with nothing else running on it | It is put in quarantine, and then its memory is **freed in the same run.** The documents say that it is "never synchronized, freed or written again in that run" | 1 of 1 each; also in the random schedules |
| T2 | Two calculations that wait on one device both report too little memory | The device is **put in quarantine,** and stays there in later runs. `ARCHITECTURE.md` and the error type say that too little memory excludes it for one run only. `STATUS.md` says that a second fault makes it lasting | 1 of 1; 21 random schedules |
| T3 | Freeing memory returns a device error | The error is **ignored.** The device is not put in quarantine, the report shows no fault, and the memory stays reserved. The next runs use the device again | 1 of 1; also in the random schedules |
| T4 | A task's result is infinite | `result.json` holds `null` in its place, says `ok: true`, and the exit status is 0. The report does not mention it. Constellation's own reader refuses the file | 1 of 1 |
| T5 | A task fails before its run, or the disk is full, in a folder that holds an older result | The exit status is 1, and the old `result.json` with `ok: true` stays. ComputeMesh gives every attempt an empty folder, so it matters only for direct use | 3 of 3 |

**What held:**

- **Results.** 47,031 random schedules with one to three faults: no wrong output. In the 9,847 with one fault, it struck in 3,141, and each of these runs recovered.
- **Memory.** In the same schedules, nothing was written, read or freed while unfinished work could use it. About 11,000 chains of six runs, with devices restored while old work was still hanging, gave the same, and at the end no memory was left, apart from T3.
- **The limits set by the caller.** In 7,050 runs with a fault, no device outside the allowed set was used.
- **Real threads.** 545 runs on the real CPU backend with Constellation's own fault injection were all right.
- **The task's file.** 66 kills left no damaged `result.json`. One left its temporary file.
- **The scripted device sees such faults.** Four copies of the core, each with one protection removed, were all caught.
- Constellation's own tests of the two crates pass here: 116 of 116.

**Seen, and not a fault:**

- A device that hangs for ever, is restored and used again keeps more memory each time: 2, 4, then 6 buffers in three runs. That is safe and documented. But the runtime has no way to ask how much is kept.
- With two faults in one recovery, only the last one lists the operations that are done again. The list also names operations that had not run yet.
- A failed task writes the error but no report. That is documented.

**Read, not tried:** a copy that never returns would block the run for ever, because only waiting for a calculation has a time limit. An error in compiling a kernel ends the run, although another device could do the work.

## Decision

A campaign on those three parts, with what ADR-0066 built and no new format.

**What to expect:** the trials have searched most of the ground for single runs already. So the campaign is less likely than the earlier ones to find a serious fault. Its use is to turn "it held once, by hand" into
evidence that others can repeat, and that will show when a later version loses it.

### The model

A new target in `rust/src/target/`, with the model name `constellation-exec-0a79ab6`.

- **Parts:** one executor; two or three devices, each with a queue; the host; one task that writes its files.
- **A step is one call to a device or one write of a file:** reserve, copy in, submit, wait, copy out, free, abandon. A device finishes its work at any moment between submitting and waiting.
- **Faults:** too little memory, a device error or a hang at any call; a hang that ends later; a restore between runs; a full disk or a kill while the task writes.
- **No arithmetic, costs or times.** The value of a tensor is a list of what it was made from. Two results are the same if the lists are.
- **The placement is given,** not computed. Every operation has a device in the scenario, and so does the plan after a fault.

### What it checks

"Promised" means that Constellation's own documents say it. Where they do not, a failure is a question for the maintainer first, not a defect.

| | Check | Promised? | Trials |
|---|---|---|---|
| `k1` | A run that succeeds returns what an undisturbed run returns | Yes: "Late results are never used" | Held |
| `k2` | No memory is written, read or freed while unfinished work may use it | Yes, §9 and §10 | Held |
| `k3` | If one device faults and another can do the work, the run succeeds | Yes, up to the limit of recoveries | Held |
| `k4` | After a device fault, the device is not freed, written or synchronized in that run | Yes, §10 | T1 breaks it |
| `k5` | A device is in quarantine if and only if it had a device fault, until it is restored | Yes, §10; `STATUS.md` differs for a second fault | T2, T3 break it |
| `k6` | Memory is free again once no work can use it | Yes, §10 | T3 breaks it |
| `k7` | A recovery uses only devices that the caller allowed | Yes, §10 | Held |
| `k8` | A result file that says `ok` belongs to this run and holds its outputs | The exit status is promised, the file is not | T4, T5 break it |
| `k9` | Every fault is in the report | Not stated | T3 breaks it |

Every check gets a negative control. For `k1` and `k2` the four damaged copies show how.

**Changed when K1 was built** ([EXP-0108](../06-experiments/EXP-0108-constellation-executor-model.md)): `k3` also asks about several devices and about a run without a fault; `k7` also about devices in quarantine and devices that ran out of memory in the run; and `k10` is new: exit status 0 only if the run succeeded. The repaired commit is the second model name, `constellation-exec-f38e3d1`, where `k8` and `k9` are promises. "Held" for `k7` in the table is about devices that the caller did not allow. The wider `k7` fails at `0a79ab6` in rare cases, because T3 passes over an error of `free` that should exclude the device.

**Changed when K2 was built** ([EXP-0109](../06-experiments/EXP-0109-constellation-harness.md)): the harness also uses `serde_json`, in the version that Constellation has locked, because it reads and writes files that Constellation reads with it. The rule below said the standard library only. Chronos still adds no dependency.

**When K3 was built** ([EXP-0110](../06-experiments/EXP-0110-constellation-predictions.md)): 246 scenarios and 474 predictions. All four kinds of schedule named below are in it. "Already known" is a list of the 2,677 earlier schedules that were kept; many random ones were not.

**When K4 was done** ([EXP-0111](../06-experiments/EXP-0111-constellation-campaign-runs.md)): all 9,890 runs agree, with no discrepancy and no run without a result. So K5 has nothing to triage except T7, which was known.

**When K5 was done** ([EXP-0112](../06-experiments/EXP-0112-constellation-campaign-triage.md)): the campaign is finished. T7 is a gap in the documents (kind 4). An [AI review](../06-experiments/ai-review-constellation-campaign-runs.md) found the data sound and the record of K4 too strong, which is corrected. It is not counted as acceptance: Constellation's maintainer has the [report](../06-experiments/constellation-campaign-report.md) and decides.

### Milestones

Each is finished and reported before the next. K1 and K3 change only Chronos.

| | Work | Done when | Shown wrong if |
|---|---|---|---|
| K1 | The model, the checks with controls, scenarios for T1 to T5 | It gives those results as observed, and breaks no check in the fault-free controls | It needs a rule that is not in the source to do so |
| K2 | A harness in Constellation as a draft pull request: a scripted device, and the real CPU backend, changing nothing in `crates/` or in the frozen files of Phase 0 | It reproduces T1 to T5 in Linux CI and keeps every call to every device | A fault lands on another call than the one named and the harness does not notice |
| K3 | Generated schedules; predictions and the campaign file, committed before any run | Every scenario says which of its results are already known | A prediction is changed after a run |
| K4 | The runs: at least 10 for each scenario, and one group with no placed fault | Each result is pass, fail, not exercised or not observable, and all are kept | A discrepancy is explained by widening a prediction |
| K5 | Triage, minimal counterexamples, corpus entries, a report to the maintainer | Every discrepancy has one of the four kinds of ADR-0052 §7 | An agent's own review is counted as acceptance |

**T1 to T5 cannot be discoveries of the campaign, and neither is what held.** New would be: chains of runs with a restore at every possible moment, faults on two devices in one recovery at every pair of calls,
faults while a run is ending with an error, and the task's files at every step.

**One thing varies between equal runs:** the order in which memory is freed, because the source keeps it in a hash map. The harness must compare that as a set.

### Rules that stay as they are

- **The affected repository repairs.** Chronos reports, and proposes no patch in the same change.
- **Research pins only.** The campaign file accepts nothing.
- **Three kinds of evidence:** the model is simulation, the harness is an implementation test on one host, and neither is an observation of production.
- **No result counts for the gates G1 and G2,** and nothing here is "hardware-validated". A scripted device and a CPU say nothing about a real GPU's driver.
- **Nothing is said about speed.** Constellation's own rule and Chronos's agree here.
- Chronos starts no process and adds no dependency. The Java project does not change. The harness is Rust with the standard library, because it only needs the core.

### Left out

- **Costs, placement, admission and calibration,** until Constellation's measurements are reviewed and its table for simulators is no longer a draft.
- **Real GPUs,** and how a driver behaves after a fault.
- **Phase 0 and ADR-04.**
- **Several threads that use one runtime.** Runs wait for each other by a lock, and Constellation tests that itself.
- **Whether the arithmetic is right.** Constellation compares it with a reference.

## Alternatives

- **A harness without a model.** The scripted device already checks `k1` to `k7` on the real code, so this is the cheapest way to keep what was found. But then there are no predictions made beforehand,
  and the results fit no format that IntelligenceOS or the regression corpus reads.
- **Report T1 to T5 and stop.** The report is written anyway. It leaves chains of runs and the evidence for later versions undone.
- **Go on to IntelligenceOS first.** Its campaign looks at how the parts work together, and gains if each part is known. But this one could wait without harm, because no fault here is urgent.
- **Wait until the runtime is on `main`.** Safer for the pin. No date is set, and the scope is frozen already.

## Consequences

- Chronos gets a fifth real target.
- Everything runs on a CPU in milliseconds, so K4 needs no special machine.
- K2 needs write access to Constellation for this session. The owner gave it on 2026-12-31. K1 does not need it.
- If the faults are repaired first, the pin stays, and the repaired commit becomes a second model name.
- **Seen in passing:** `Cargo.toml` names a licence (MIT or Apache-2.0), but neither branch holds a licence file. The maintainer should know, because the repository is public. The model copies no code.

## Questions for the owner

All five were answered on 2026-12-29 as recommended: "accepted". The [repair request](../06-experiments/constellation-repair-request.md) is ready to paste.

1. **Is the executor stable enough to model, and does the older rule allow it?** Recommended: yes. It is frozen by your decision and documented, and a model without costs needs no calibration data.
2. **Which commit?** Recommended: `0a79ab6` on `runtime-rust`. The core of the newer branch is the same, and that branch still changes.
3. **Should Constellation repair T1 to T5 before the model is built?** Recommended: yes. They are small, and T4 comes first, because a result is lost without a word. For T1 and T2 a change of the documents may be enough.
   Its freeze allows "fixes found by measurement". Chronos writes the report, for you to paste into Constellation's session.
4. **May the harness go into Constellation, as a draft pull request against `runtime-rust`?** Recommended: yes, in a folder of its own. It is needed only from K2 on, and so is the write access.
5. **Who reviews the campaign independently?** Recommended: an AI agent that wrote neither side, as [ADR-0071](0071-ai-review-counts.md) allows. This does not replace the review that Constellation asks for its own evidence.

## Relationships

- Builds on [ADR-0052](0052-computemesh-real-system-differential.md) and [ADR-0066](0066-shared-reliability-infrastructure.md), and follows the form of
  [ADR-0070](0070-sandbox-authority-campaign.md) and [ADR-0073](0073-neuralsurgeon-run-record-campaign.md).
- After it, in the directive's order: IntelligenceOS.

## AI assistance

Drafted by Claude Code, which also ran the trials. No other agent has reviewed it. The student should be able to explain why a result that arrives late must be recognised and not only ignored, why memory
that a hanging device may still write cannot be used again, and why a scripted device can prove a fault but never prove that a real GPU has none.
