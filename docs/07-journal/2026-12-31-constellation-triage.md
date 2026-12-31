---
title: "2026-12-31 — What came of the Constellation campaign"
type: journal
status: verified
created: 2026-12-31
updated: 2026-12-31
tags: [chronos]
---

# 2026-12-31 — What came of the Constellation campaign

## Done

- K5 of [ADR-0075](../05-decisions/0075-constellation-executor-campaign.md) ([EXP-0112](../06-experiments/EXP-0112-constellation-campaign-triage.md)). The campaign is finished.
- An independent [AI review](../06-experiments/ai-review-constellation-campaign-runs.md) of the runs. The data are sound. Two statements of EXP-0111 were wrong, and it claimed too much. It is corrected.
- Nine small failures in the regression corpus, `CN-1` to `CN-9`. All 360 runs are as predicted.
- A [report](../06-experiments/constellation-campaign-report.md) for the owner to paste.

## Learned

- **"It seems to change nothing" from reading the source was wrong twice.** A trial with an error of another kind showed harm both times.
- **A harness can help the program it tests.** Ours never made a failed device the cheapest, so an executor that forgets to avoid it still looked right.
- **A table can compare two different rules without saying so.** `k4` seemed to fall from 141 to 7. With one rule it falls from 19 to 7.
- **A safeguard can be missing from every test and still matter.** One protects results even when nothing fails, and neither side has a test for it.
- **A test that fails once under damage proves nothing until it has run without damage.** One of Constellation's tests fails here by itself in 2 of 4 runs.
- **My first quick recount of `k4` was wrong.** It did not give the recorded numbers, so I used the real checker with one line changed.

## Next

The owner pastes the report, and decides about the plan for IntelligenceOS, the last campaign of Phase 3.

## AI assistance

Claude Code made the small failures, repeated the reviewer's trials and wrote this record. Another AI agent did the review. The owner decided to start it.
