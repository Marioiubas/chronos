---
title: "2026-12-20 — D5: triage and a confirmation run"
type: journal
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# 2026-12-20 — D5: triage and a confirmation run

## Intent

The owner said "Start D5". D5 is ADR-0052's last milestone:

- triage every discrepancy into §7's kinds;
- draft regression contracts for real defects;
- write a summary report.

## Changes and rationale

- **Triage.** I read every committed differential report (EXP-0048–0050) and
  listed each `discrepancy`: 24 verdicts, from one scenario's runs in D2 and
  D4. I added the unrecorded i3 proxy error from D2's exploratory run. The
  table is `data/exp-0051/triage.csv`.
  - All three items are harness errors (kind 2).
  - There is no model error, under-specified prediction or ComputeMesh
    defect, so no regression contract was drafted.
- **Confirmation run.** D2 and D3 ran while workers joined in a race. To
  rest the summary on one harness, I reran the four scenarios not yet run at
  `3114ac3`, ten times each.
- **Two documented facts, checked against ComputeMesh's documentation.**
  - The H4 orphans are documented ("on Unix nothing kills them").
  - The repeated `CMESH_ATTEMPT=1` after a restart follows from two documented
    sentences, but is not stated outright. I noted it for the owner and did not
    call it a defect.
- **Records.**
  - [EXP-0051](../06-experiments/EXP-0051-computemesh-differential-summary.md);
  - ADR-0052's new "D5 as run" section;
  - the indexes, backlog, handoff and integration file.

## Verification

- **Confirmation run**, 1330.86 s, harness `3114ac3`, `src/` at `v1.2.1`:
  - 4 scenarios × 10 runs: 440 agree, 10 reproduced (H4), 0 discrepancies;
  - workers joined in the scenario's order in every run.
- **Chronos.** The binary is built from `cc05ca5` with a clean tree.
  `verify-evidence` verified all 8 bundles.
- **Limits.** These are implementation tests on one host, not production
  observations. They are agreement on finite runs, not proof.

## Problems and lessons

- **The background run seemed stuck at first.** It had only just started.
  Read the process start times before suspecting a hang.
- **Every discrepancy came from my own harness.** The differential method
  catches harness mistakes as readily as system defects. That is why §7 asks
  for triage before attribution.

## Next

The campaign is closed. Every further step is the owner's:

- Q4 and Q5;
- whether to document the `CMESH_ATTEMPT` nuance;
- what to do with the draft pull requests.

## AI assistance

Claude (an AI assistant) did the triage, ran the confirmation run and drafted
these records. The verdicts are Chronos's `compare` output.
