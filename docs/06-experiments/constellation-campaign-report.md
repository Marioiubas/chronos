---
title: "Report of the Chronos campaign to Constellation"
type: reference
status: verified
created: 2026-12-31
updated: 2026-12-31
tags: [chronos]
---

# Report of the Chronos campaign to Constellation

**For the owner to paste,** the whole block. Nothing in it is urgent. The evidence is in [EXP-0111](EXP-0111-constellation-campaign-runs.md) and [EXP-0112](EXP-0112-constellation-campaign-triage.md).

```text
Report from the Chronos session to Constellation: the campaign on the executor is finished. No new fault was found. Two small questions are
for you to decide, and there are four places where a test would help. Nothing is urgent.

WHAT WAS DONE
- 246 fault schedules: a device fails, hangs or has too little memory at a named call, up to three times, over one to three runs with
  restores between them; and tasks that are killed or find a full disk while they write their files.
- For each, Chronos wrote down first what should happen, from a model of your source. Then the real executor ran, ten times each and in up to
  three ways: with a scripted device, with your CPU device, and through the command-line program. 5,160 runs at f38e3d1 and 4,730 at
  0a79ab6, before the repairs.

WHAT CAME OUT
- Every run did what was predicted.
- f38e3d1: one check fails, in 7 of 246 schedules. That is question 1.
- 0a79ab6: the failures you have repaired, T1 to T6 and the two you found yourself on the way.

QUESTION 1 (T7): MAY A FAILED DEVICE BE FREED WHILE OLDER WORK IS OUT?
- Seen, 10 of 10 times: a device hangs in one run and is restored while its old work is still out. In the next run it fails again, and the
  memory of that run is freed at once.
- ARCHITECTURE.md, sections 9 and 10, step 2, and the text of the Device trait say: freed only when none of its work is outstanding.
- It is not dangerous. The old work does not use that memory, and no memory was ever freed while work could use it.
- Cause: the executor looks only at the abandoned work of the present run, not at the leftovers of earlier ones.
- Either is enough: say "none of its work that may use that memory", or let the run look at the leftovers too.

QUESTION 2: SHOULD A RUN FAIL IF EVERY OUTPUT IS THERE?
- A device fails when nothing is left to do, and no recovery is allowed any more. The run ends with an error, although it has every output.
  With a recovery left, the same run succeeds. That may be what you want. If so, a sentence in section 10 would say it.

FOUR PLACES THAT NO TEST HOLDS
An independent AI review took safeguards out of a copy of f38e3d1. For these four, neither the schedules nor your own 169 tests (core, cpu,
computemesh, integration) noticed. Your code has all four and is right; a test would only keep it so. The first matters most.
1. executor_attempt.rs: `self.fence.entry((d, os)).or_default().push(ticket)`, the fence on a launch's own output. Without it results can be
   wrong with no fault at all. To see it: devices d0 and d1, inputs a and b; x from a on d0, and nobody uses x; y from b on d1; z from a and y
   on d0; the only output is z. Then d0 writes y into the memory of x while the launch of x is still out.
2. executor_run.rs: `if late_wait_failed(&e)` at the end of a run. To see it: a launch on d0 is out of memory, a submit on d1 fails with an
   error that is no device fault, such as InvalidArgument, and the wait for the old work on d0 then fails with a device error. Without the line
   d0 is not in quarantine.
3. executor_run.rs: the devices that failed before the run stay excluded from a later new plan. No schedule shows it yet.
4. task.rs: `is_finite`. With `is_infinite` in its place nothing fails, so no test has a NaN in an output.

ONE OF YOUR TESTS IS NOT STEADY HERE
a4_heavy_offload_is_admitted_and_runs_correctly failed in 2 of 4 runs of the unchanged f38e3d1, in release, on a shared Linux machine with 4
cores. It depends on measured speed, so it may only be this machine.

WHAT IT DOES NOT SAY
- Not that the executor has no fault. The model was built from your source, so a mistake that a reader would also make can hide in both.
- Not that every repair and safeguard was put to the test. See the four places above.
- Nothing about real GPUs, speed, costs, how devices are chosen, several threads, time limits, arithmetic or loss of power.
- One Linux machine, with devices that answer as they are told. It is not an observation of real use. It accepts nothing and counts for
  neither G1 nor G2. No person has reviewed it.

THE HARNESS
It is draft pull request 3, harness/fault-schedule. It changes nothing in crates/ or in the frozen files of Phase 0. Whether you want to keep
it, and the merge, are the owner's decision. The nine smallest failures are in Chronos, in rust/differential/constellation-exec-small, and run
with it.
```
