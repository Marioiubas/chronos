---
title: "2026-12-30 — A second request for Constellation"
type: journal
status: verified
created: 2026-12-30
updated: 2026-12-30
tags: [chronos]
---

# 2026-12-30 — A second request for Constellation

## Done

- The owner chose to have T6 repaired before the merge. The [request](../06-experiments/constellation-second-repair-request.md) has four tests: three fail at `90d4f7e`, one is a guard.
- A small repair in a scratch copy passes them, and 262,148 random runs with it. It is described in the request; Constellation writes its own.
- No code of Chronos changed, and nothing was changed in Constellation.

## Learned

- **The obvious repair has a trap here too.** If a timeout of old work counts as a new fault, a device with one lost launch can never be restored. A guard test keeps that away.
- **A new rule can contradict a test that is one day old.** Constellation's own test expects `restore` to answer "ok". The request names it and leaves the decision there.
- **Ask whether a refusal can last for ever.** It cannot with the backends of today. That was read in their code, not tested.

## Next

Constellation repairs T6, Chronos tests that commit on Linux, the owner merges, then K1.

## AI assistance

Claude Code wrote the tests, the scratch repair and the request. No other agent has reviewed them.
