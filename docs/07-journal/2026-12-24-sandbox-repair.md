---
title: "2026-12-24 — Sandbox's repair on Linux"
type: journal
status: verified
created: 2026-12-24
updated: 2026-12-24
tags: [chronos]
---

# 2026-12-24 — Sandbox's repair on Linux

The owner brought the Sandbox session's report and asked for a test under a new model name, on Linux first
([EXP-0080](../06-experiments/EXP-0080-sandbox-repair-linux.md)).

- **The repair holds.** T1 to T4 and T6 end as Sandbox's ADR-076 says, in every trial. T5 is left to the owner.
- **A lease can still be overrun.** The lease check shares its threads with hashing and with waiting for the log. The model had said so before anybody tried it.
- **A random search was new.** It ran four million schedules. At first it found faults in our own model and checker, and I corrected those, each with a control.
- **The search was too weak at first.** It missed T3 in the old model, and did not notice when some of the seven repairs were missing. Now a test demands that it notices all of them.
- **A full disk misled me for a while.** Two tests of the old commit failed only because my build had filled the disk. They pass now.
- **To explain.** Why "no failure in four million runs" says little until one knows that the search can fail.

AI assistance: Claude ran the trials, wrote the model, the search and this page. Another Claude session wrote the repair.

**Later that day.** The owner decided: T7 and T8 are repaired before anything is published, T5 ends the attempt without calling it revoked, and then the repair goes to GitHub with an
AI review. The [follow-up](../06-experiments/sandbox-authority-followup.md) says so to the Sandbox session.

The owner then dropped the human review for this campaign: an AI review counts as much
([ADR-0070](../05-decisions/0070-sandbox-authority-campaign.md)). Records still name the reviewer as an AI.

Then the owner made that the rule for all repositories ([ADR-0071](../05-decisions/0071-ai-review-counts.md)).

**The second repair.** The owner brought commit `0c6b0cf` ([EXP-0081](../06-experiments/EXP-0081-sandbox-second-repair-linux.md)). All old trials end as they should. Reading the code gave one suspicion that a Mac cannot show:
the thread that must be on time waits for a dying process. A frozen disk confirmed it. To explain: a repair that moves work to one place also moves every wait there.

**The second review, 2026-12-25.** Another AI agent read the second repair without seeing my results ([answers](../06-experiments/ai-review-sandbox-second-repair.md)). It found the same thread that waits, and three more things. It also proved me wrong:
I had written that the repair brought T12, but the version before it is later still. I had not run a control for that sentence. To explain: "new" is a claim about two versions, so it needs a run of both.

**The third repair, 2026-12-25.** All fifteen old faults are gone on Linux ([EXP-0082](../06-experiments/EXP-0082-sandbox-third-repair-linux.md)), and there is one new one: work that is finished in time can be called
late. The author and the [reviewer](../06-experiments/ai-review-sandbox-third-repair.md) found it separately. To explain: a time rounded down to a second makes every limit up to a second shorter. One rule must be measured
with one clock everywhere.

**The fourth repair, 2026-12-25.** T1 to T18 are gone on Linux ([EXP-0083](../06-experiments/EXP-0083-sandbox-fourth-repair-linux.md)). The author's guess about the cause of T17 was wrong, and the other session copied it into its documents. The
[reviewer](../06-experiments/ai-review-sandbox-fourth-repair.md) found that by changing one thing at a time. To explain: a repair that works does not prove the explanation that came with it.

**The draft pull request, 2026-12-25.** The owner let Sandbox publish the repairs as a draft ([EXP-0084](../06-experiments/EXP-0084-sandbox-draft-pull-request-linux.md)). The [reviewer](../06-experiments/ai-review-sandbox-draft-pull-request.md) asked the last
review's question again about another kind of process and found that the repair did not cover it. To explain: a request should name the goal ("the file stays as long as the daemon"), not only the case that was seen.

**Merged, 2026-12-25.** The last commit removes `brokerd.pid` as the last thing the daemon does, and it holds on Linux ([EXP-0084](../06-experiments/EXP-0084-sandbox-draft-pull-request-linux.md)). The merge came before that test and before a review of
that commit. The tests found nothing against it.
