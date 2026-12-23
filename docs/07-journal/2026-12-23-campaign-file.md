---
title: "2026-12-23 — The s5 correction and the campaign file"
type: journal
status: verified
created: 2026-12-23
updated: 2026-12-23
tags: [chronos]
---

# 2026-12-23 — The s5 correction and the campaign file

The owner approved both steps.

- **`s5` corrected** as `computemesh-1.3.0+m3` ([ADR-0068](../05-decisions/0068-s5-counts-the-first-report.md)). It had
  failed a correct replica that ends in the tick it starts. The 33 false failures of EXP-0072 are gone and no past
  verdict changed.
- **P6 built** ([EXP-0073](../06-experiments/EXP-0073-campaign-file.md)). One file states a campaign and one command
  compares all of it. EXP-0069 comes back row for row, and one missing run makes it `incomplete`.
- **Changed on the way.** My first rule called any unknown directory beside the platforms extra. EXP-0069's data has one,
  with C1-1's saved contract, which is no run. The rule is now about runs: a `run-N.json` that no platform states is
  extra, wherever it is.
- **Proposed** to IntelligenceOS with the owner's word, as draft [IntelligenceOS#17](https://github.com/Marioiubas/intelligenceos/pull/17). Nothing there
  reads it yet. Of 1,655 changed files, `campaign` accepted none that the proposed schema refuses. It refused 94 that the
  schema accepts, all under rules a schema cannot express.
- **C1-1 is fixed.** ComputeMesh's maintainer changed the code ([`c5da8ee`](https://github.com/Marioiubas/computemesh/commit/c5da8ee670f34694161bb7f391c5d18aa6f0e460)) and kept the reported tests. I ran
  those tests on the fix, unchanged, and they pass. The defect was predicted here, seen in real runs, and
  is now fixed there.
- **To explain.** Why a missing run may not be ignored: the run that is missing can be the one that failed.

AI assistance: Claude wrote the code, the tests, the records and this page.
