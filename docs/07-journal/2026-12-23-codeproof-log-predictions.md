---
title: "2026-12-23 — Predictions for CodeProof's log"
type: journal
status: verified
created: 2026-12-23
updated: 2026-12-23
tags: [chronos]
---

# 2026-12-23 — Predictions for CodeProof's log

The owner asked for L3 of [ADR-0069](../05-decisions/0069-codeproof-log-campaign.md) while the report to CodeProof's maintainer is open.

- **Searched.** Five spaces, committed before they ran, with 30,567 runs. No new cause of failure
  ([EXP-0075](../06-experiments/EXP-0075-codeproof-log-predictions.md)).
- **Found a wrong check of my own.** `l3` blamed an append for what another writer did later. Corrected before any prediction used it.
- **Predicted.** 33 scenarios. 30 of them give one result whatever the small delays are. Three have no pauses and leave the order open.
- **A test found a gap.** No scenario predicted that `l7b` holds, so a harness that always reports a failure would have passed there.
- **Not done.** The campaign file, because it has to name a harness that does not exist yet.
- **To explain.** Why the scenarios that must *not* fail matter as much as those that must.

AI assistance: Claude wrote the code, the scenarios, the records and this page.
