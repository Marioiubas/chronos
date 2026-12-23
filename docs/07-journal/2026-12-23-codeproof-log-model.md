---
title: "2026-12-23 — A model of CodeProof's log"
type: journal
status: verified
created: 2026-12-23
updated: 2026-12-23
tags: [chronos]
---

# 2026-12-23 — A model of CodeProof's log

The owner accepted [ADR-0069](../05-decisions/0069-codeproof-log-campaign.md) and asked for L1.

- **Built.** `codeproof-log-1.0.0-rc.5`, the first model besides ComputeMesh's of a real program, and the first where a tick is a step
  and not a time ([EXP-0074](../06-experiments/EXP-0074-codeproof-log-model.md)). No shared format changed.
- **It gives what the trials gave,** and is silent in the three controls. Three of its predictions are untried.
- **Changed on the way.** ADR-0069's `l7` was two statements in one. The one that CodeProof promises stays an invariant. The other
  is a question.
- **Two old tests changed,** because they used `codeproof` as the name of a system without a model. What replaced them is
  stricter: one system's runs are never compared with another's prediction.
- **Drafted, not sent.** [A private report](../06-experiments/codeproof-log-private-report.md) of T1 to T4 for CodeProof's maintainer. Its
  commands were run on the pinned build and gave the same exit statuses.
- **To explain.** Why the checker rebuilds the log from the trace: a check that trusts the model's own file cannot see the model's mistakes.

AI assistance: Claude wrote the code, the tests, the records and this page.
