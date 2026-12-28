---
title: "2026-12-28 — A harness for the real NeuralSurgeon"
type: journal
status: verified
created: 2026-12-28
updated: 2026-12-28
tags: [chronos]
---

# 2026-12-28 — A harness for the real NeuralSurgeon

## Done

- N2 of [ADR-0073](../05-decisions/0073-neuralsurgeon-run-record-campaign.md): the harness, a draft pull request in NeuralSurgeon, [Marioiubas/NeuralSurgeon#16](https://github.com/Marioiubas/NeuralSurgeon/pull/16) ([EXP-0100](../06-experiments/EXP-0100-neuralsurgeon-harness.md)).
- An [AI review](../06-experiments/ai-review-neuralsurgeon-harness.md) in two rounds, with the answers.

## Learned

- **The harness failed the one test that the plan had written down for it.** A kill could land too early and still count. My own checks did not show it, because each of them struck at a step of a single call.
- **Repeat every run.** One of three was different, although the order of the steps was the same. The cause was the length of a file: a snapshot holds the state of random generators that my script had not seeded.
- **A check that takes its list of cases from the code it tests can lose cases in silence.** It now has the number written down.
- **A "good" run needs evidence, and so does a "bad" one.** Two corrections threw out runs that were right.

## Next

The pull request's Linux CI passed later on the same day, with the same 318 results. N3 comes next, on the owner's word.

## AI assistance

Claude Code wrote this, and the harness. Another agent reviewed it.
