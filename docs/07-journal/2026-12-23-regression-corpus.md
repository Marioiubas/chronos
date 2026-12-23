---
title: "2026-12-23 — The regression corpus"
type: journal
status: verified
created: 2026-12-23
updated: 2026-12-23
tags: [chronos]
---

# 2026-12-23 — The regression corpus

[ADR-0066](../05-decisions/0066-shared-reliability-infrastructure.md), P5.

- **Built.** `rust/corpus/` has one entry for each of CM13-04, CM13-05, CM13-06 and C1-1. `corpus-check` runs each
  scenario on the version with the defect and on the fixed one.
- **Checked.** All four behave as recorded. An entry with a wrong digest is refused, for the scenario and for the evidence.
- **Not known.** No digest exists for a real rc.6 run of CM13-06. The entry says so.
- **To explain.** Why the same scenario must fail on one version and pass on the other: a check that always fails, or one
  that never looks, would otherwise seem to work.

AI assistance: Claude wrote the code, the tests, the entries and this page.
