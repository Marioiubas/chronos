---
title: "2026-12-24 — The triage of CodeProof's log"
type: journal
status: verified
created: 2026-12-24
updated: 2026-12-24
tags: [chronos]
---

# 2026-12-24 — The triage of CodeProof's log

The owner said to start L5 of [ADR-0069](../05-decisions/0069-codeproof-log-campaign.md).

- **Five causes behind thirteen failing scenarios** ([EXP-0078](../06-experiments/EXP-0078-codeproof-log-triage.md)). Three more scenarios show a behaviour that CodeProof documents. Two are proposed
  as defects and are in the regression corpus.
- **The most serious one needs no delay.** I had written in CodeProof's pull request that it needs long pauses. That was wrong: 17 of 1,500 plain trials damaged the log.
- **A wrong guess of mine.** The harness could not judge two minimal scenarios. I blamed the killed writer and moved the kill, and the next 20 runs were inconclusive
  too. The cause is the empty log file that CodeProof creates before its first entry.
- **The [report](../06-experiments/codeproof-log-report.md) is [posted on codeproof#63](https://github.com/Marioiubas/codeproof/pull/63#issuecomment-8028481669).** It says more than was public, so I asked the owner first. The
  wrong sentence there is corrected too.
- **To explain.** Why reading a lock again before removing it does not close the race.

AI assistance: Claude made the triage, the runs and this page.
