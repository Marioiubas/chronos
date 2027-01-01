---
title: "Report of the Chronos campaign to IntelligenceOS"
type: reference
status: verified
created: 2027-01-01
updated: 2027-01-01
tags: [chronos]
---

# Report of the Chronos campaign to IntelligenceOS

**For the owner to paste,** the whole block. Nothing in it is urgent. The evidence is in [EXP-0118](EXP-0118-intelligenceos-control-runs.md) and [EXP-0119](EXP-0119-intelligenceos-campaign-triage.md).

```text
Report from the Chronos session to IntelligenceOS: the campaign on deployments, rollbacks, promotions, gates, the control API and the
gateway is finished. Your repairs of T1 to T10 held in every schedule that asked for them. Two small gaps and three questions are for you
to decide. Nothing is urgent.

WHAT WAS DONE
- 617 fault schedules: a program is held or killed at a named read or write of the ledger, the ledger cannot be read or written for a time,
  or the clock moves. For each, Chronos wrote down first what should happen, from a model of your source. Then the real intelos ran, ten
  times each: 6,170 runs at f9a021b and 5,870 at 209ae9f, before the repairs.

WHAT CAME OUT
- 616 of 617 schedules did what was predicted. In the other one Chronos's model was wrong, and not your program.
- 209ae9f: T1 to T10 show again. f9a021b: none of them does.

GAP 1: THE DATA CAN CHANGE WHILE A DEPLOYMENT IS BEING DECIDED
- Seen at f9a021b: `deploy` looks at the evaluation and at the files it names. Before it records, somebody changes the data, or the age limit
  runs out. The deployment is recorded, on an evaluation that no longer counts.
- append_unless_newer looks for newer records in that moment, and not at files, age or configuration again.
- The window is short. Either is enough: look once more right before the append, or say in ARCHITECTURE.md, beside "Reading the evidence and
  appending the deployment are separate steps", that these three are as of the reading. To try it: small-data-changes-during-a-deploy.

GAP 2: A TRAINING CAN LEAVE HALF OF ITS RECORD
- `intelos train` writes NeuralSurgeon's record first and its own training_run after it, in two transactions.
- Seen at f9a021b: the ledger cannot be written at the second one. The command ends with an error and status 2, and NeuralSurgeon's FAIL
  stays. A gate without requirements fails from then on.
- Seen too: a second training, with warnings, is killed between the two. A later `deploy` looks only at training_run, finds the earlier
  one that passed, and is recorded. Without the kill it is refused ("training run is fail").
- I found no sentence in docs/ that says whether this is wanted. Either is enough: one transaction for both, or a sentence.

THREE QUESTIONS
1. max_age. ARCHITECTURE.md and INTEGRATION_SPEC.md say that evidence from the future does not count. That holds only where the
   configuration sets max_age, as THREAT_MODEL.md says. Without it such evidence passes. Which one is meant?
2. A training that failed stays NeuralSurgeon's newest word on its run. A second, good training under another run name does not replace
   it, and a gate without requirements goes on failing. Is that wanted?
3. `deploy --waive` on a model that is no fine-tune ignores the waiver, and `promote --waive` refuses. Should both do the same?

NOT PROMISED, AND SO NOT COUNTED AGAINST YOU
- While the ledger cannot be written, a refused request has no record.
- A rollback without --undo undoes the newest deployment, also if somebody else has just made it. With --undo it never did.

WHERE A TEST WOULD HELP
An independent AI review damaged a copy of f9a021b. Nothing in these schedules noticed the following. Chronos did not try your own tests on
them. Your code has all of it right; a test would only keep it so.
- The record of a request names the model that answered.
- The record of a deployment says whether the policy was approved.
- /healthz says when something is wrong.
- A request that the model server fails leaves a record of its outcome.
Also: a read error that lasts a moment reaches the user as "database disk image is malformed". The test causes a part of that, but a user
could take it for a lost ledger.

WHAT IT DOES NOT SAY
- Not that there is no fault. The model and the checks come from your source, so a mistake that a reader would also make can hide.
- Not that every safeguard was asked. 25 of 98 that were taken out went unnoticed in the campaign. Scenarios written for them notice 23.
- Nothing about speed, two gateways, requests at the same moment, streaming, tokens, signed policies or loss of power.
- One Linux machine, with stand-ins for the model server and for codeproof. It is no observation of real use, and it accepts nothing.
  No person has reviewed it.

THE HARNESS
It is draft pull request 23, harness/fault-schedule. It changes nothing in src/. Whether you want to keep it, and the merge, are the owner's
decision. The smallest schedule for each of T1 to T10 and for gap 1 is in Chronos, in rust/differential/intelos-control-small, and runs with
it. Gap 2 is its scenario training-half-recorded.
```
