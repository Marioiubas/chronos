---
title: "2026-12-24 — The campaign file for CodeProof's log"
type: journal
status: verified
created: 2026-12-24
updated: 2026-12-24
tags: [chronos]
---

# 2026-12-24 — The campaign file for CodeProof's log

The owner left the choice of the next step to me. I chose the rest of L3 of [ADR-0069](../05-decisions/0069-codeproof-log-campaign.md).

- **Added the 23 untried scenarios** to the harness in draft [codeproof#63](https://github.com/Marioiubas/codeproof/pull/63), without running them. The
  harness leaves them out unless told otherwise, and now checks that it can read all 33.
- **Wrote the [campaign file](../../rust/campaigns/codeproof-1.0.0-rc.5-log.json)**: 33 scenarios, 10 runs each, one binary, one harness commit, and who
  must review.
- **Rehearsed it with the ten known scenarios.** The first look showed that every run would have been refused: `campaign` wants the
  digest of an archive, and the harness gave none. Finding that after 330 runs would have cost all of them.
- **A check seemed to be missing** from the harness's output. Two threads had printed on one line. The checks now count themselves.
- **Not done.** None of the 330 runs, and no independent review.
- **To explain.** Why the file is committed before the runs, and why a changed harness needs a new file.

AI assistance: Claude wrote the file, the changes and this page.
