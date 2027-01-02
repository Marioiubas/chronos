---
title: "Report for ComputeMesh: a stop that fails, at 1.7.0"
type: reference
status: verified
created: 2027-01-02
updated: 2027-01-02
tags: [chronos]
---

# Report for ComputeMesh: a stop that fails, at 1.7.0

For the owner to paste into ComputeMesh. Everything was seen on Linux x86-64 with the released 1.7.0, `88b176efd77a075d137f4952217bd346a0bf7f95`. These are implementation tests on one host. They accept nothing.

---

**The repair from 1.4.1 (`c5da8ee`) holds.** Chronos ran 31 scenarios ten times each on 1.7.0, nine of them about a stop that cannot be saved. 309 of 310 runs could be judged, and each is as your documents promise. The service runs again after a restart, and a stop that is repeated lasts.

**1. One way to lose the service is left (`C1-2`, please decide).** `docs/failure-semantics.md` says about a stop or cancel that could not be saved: it "does not survive a restart: the job continues".

- **What happens:** after the failed stop the job counts as finished in memory. Retention then deletes it like any finished job, and that deletion is saved. `Scheduler::gc` in `src/scheduler.rs` does not ask if the cancel was ever committed. After a restart there is `no job 1`.
- **To see it:** start a service, hold `state.db` with `BEGIN EXCLUSIVE`, run `cmesh service stop` (it fails with `accepted but not persisted`), and let go of the file. Let more jobs finish than `--max-finished-jobs` allows, then kill and restart the coordinator. The service was gone in 8 of 8 trials. Three of them used the default settings, with 1,002 small jobs.
- **Without the failed stop** the same service came back in 5 of 5 trials.
- **When it can happen:** the client does not repeat the stop, and then 1,000 other jobs finish, or by the source 168 hours pass, before the restart. That is rare, but then the service is gone for good.
- **By the source it concerns every job,** not only services. I tried it with a service only.
- **Two ways out, and the choice is yours:** retention leaves a job alone as long as its cancel is not committed, or the document says that the promise ends when the job expires.

**2. A hint for people who upgrade.** If a service was lost by the old fault in 1.3.0, 1.7.0 brings it back. It does not if 1.3.0 was restarted once more before the upgrade. Your document says "unless the job has finished since", but a reader may not see that a restart is enough for that.

**3. A question from before is still open:** may `restarts` count a start that failed and that the coordinator never heard of?

The harness is in the draft [computemesh#79](https://github.com/Marioiubas/computemesh/pull/79). How to repeat number 1 is in Chronos, `docs/06-experiments/data/exp-0123/after-review/`. Chronos proposes no patch. When something is repaired, tell me the commit and I test it.
