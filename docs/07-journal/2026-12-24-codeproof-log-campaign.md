---
title: "2026-12-24 — The campaign on CodeProof's log"
type: journal
status: verified
created: 2026-12-24
updated: 2026-12-24
tags: [chronos]
---

# 2026-12-24 — The campaign on CodeProof's log

The owner said to start L4 of [ADR-0069](../05-decisions/0069-codeproof-log-campaign.md) in CodeProof's CI.

- **330 runs, none missing, no discrepancy** ([EXP-0077](../06-experiments/EXP-0077-codeproof-log-campaign.md)). Every failure the model predicted for
  untried scenarios happened.
- **One log was damaged without any added delay.** CodeProof's threat model names the case as not reproduced in 300 trials.
- **My first look said "0 of 330".** I had read the run's number wrongly and downloaded nothing. `campaign` reported 330 gaps and did not agree by accident.
- **A CI failure that is not part of the campaign.** One of CodeProof's own tests failed once: an interrupted CodeProof left its test command running. The command is
  started before it is registered for the cleanup. With `strace` delaying the start's return by 0.3 s, it happened in 3 of 3 runs. Explained
  [on the pull request](https://github.com/Marioiubas/codeproof/pull/63#issuecomment-8020683093); nothing in `src/` was changed.
- **Not done.** L5: triage, minimal counterexamples, corpus entries and the report to the maintainer.
- **To explain.** Why no discrepancy is good news for the model and bad news for the log.

AI assistance: Claude made the runs, the comparison and this page.
