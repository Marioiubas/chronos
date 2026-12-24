---
title: "2026-12-24 — A model of Sandbox's authority records"
type: journal
status: verified
created: 2026-12-24
updated: 2026-12-24
tags: [chronos]
---

# 2026-12-24 — A model of Sandbox's authority records

The owner accepted [ADR-0070](../05-decisions/0070-sandbox-authority-campaign.md) with the recommended answers. S1 is done
([EXP-0079](../06-experiments/EXP-0079-sandbox-authority-model.md)).

- **The model gives the five trials as observed,** and the old races of chronos#3 and #5 when Sandbox's repairs are off.
- **It found something the trials had not.** Sandbox looks for a revocation, then hashes the outputs, then answers. The model said that a revocation in between
  is reported as done while the attempt succeeds. I tried it on the real program afterwards: 3 of 3.
- **A check was worded too broadly.** `b1` would have blamed Sandbox for a limit that it documents. I made it precise before any campaign run, and wrote that down.
- **Four checks were missing** for the old races. They were added.
- **#5's early hand-over did not fail at first.** In the model a launch takes longer than one lease check. #5's own counterexample also needed a clock that is a little behind,
  and with that it fails.
- **Two tests of the registry used the name "sandbox"** for a system without a model. They now use "aegisq".
- **Private.** The [report](../06-experiments/sandbox-authority-private-report.md) goes to the owner only.
- **To explain.** Why a check made before the answer is not a check at the answer.

AI assistance: Claude read the source, wrote the model, ran the trial and wrote this page.
