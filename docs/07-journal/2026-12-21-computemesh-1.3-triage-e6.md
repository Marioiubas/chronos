---
title: "2026-12-21 — Triage of the ComputeMesh 1.3.0-rc.3 campaign (E6)"
type: journal
status: verified
created: 2026-12-21
updated: 2026-12-21
tags: [chronos]
---

# 2026-12-21 — Triage of the ComputeMesh 1.3.0-rc.3 campaign (E6)

## Intent

Sort every divergence from E5 into ADR-0052 §7's kinds or ADR-0053's kind 5
([EXP-0058](../06-experiments/EXP-0058-computemesh-1.3-triage.md)).

## What was done

- **Two observer errors were fixed in the harness (`892c6ef`).** Both came
  from the macOS run.
  - s7 judged a check child by its pid alone. It now uses the pid and the
    process's start time.
  - The stop timing was judged against the stop's acknowledgement. It is now
    judged against the time the stop was requested.
- **Reruns, at `892c6ef` and again at `371794f`.** The fixed scenarios ran
  again on Linux and on the Mac, the latter under the same seven-job load.
  `371794f` adds a description of any check child that lives too long.
- **The service-stop timing error is gone:** 10 of 10 runs passed.
- **s7 did not go away.** Part of E5's signal was reused pids. The rest is a
  real `sleep` that outlived its check, whose parent was the check's
  unreaped leader. It appeared in 6 of 20 runs, on macOS under load only. It
  is a candidate defect, with no contract until a standalone repro exists.
- **The other carried-over items:**
  - The race (E6-1) is kind 3.
  - The s1 mismatch (E6-2) is kind 1, a model error, left for a new model
    version.
  - The wrapper kill (E6-5) is documented behaviour.
  - D-1 and D-2 are kind 5.

## AI assistance

The harness changes, runs, triage and notes were made by Claude Code. The
classifications are proposals for the owner's review, not reviews or signoffs.
