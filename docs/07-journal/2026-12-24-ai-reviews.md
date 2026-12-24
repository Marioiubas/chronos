---
title: "Journal — 2026-12-24, AI reviews"
type: journal
status: active
created: 2026-12-24
updated: 2026-12-24
tags: [chronos]
---

# Journal — 2026-12-24, AI reviews

The owner decided that an AI review counts as an independent one ([ADR-0071](../05-decisions/0071-ai-review-counts.md)), and started one for each campaign: ComputeMesh, CodeProof and Sandbox.

**CodeProof** came back first: [nine findings, all right](../06-experiments/ai-review-codeproof-log.md). I repeated the important ones on the real program. The best one is a hole in `l4`, which
model and harness share. Two implementations of one definition agree on the same mistake, so their agreement does not test the definition.

**ComputeMesh** came second: [nine findings, all right](../06-experiments/ai-review-computemesh-services.md). The reviewer built a ComputeMesh with faults in it, which I had never done. A wrong port
on every endpoint, a late health kill and a hidden `unhealthy` all passed. A test of the judges is not a test of the harness: the fault has to be in the system.
