---
title: "2026-12-30 — Constellation's repairs on Linux"
type: journal
status: verified
created: 2026-12-30
updated: 2026-12-30
tags: [chronos]
---

# 2026-12-30 — Constellation's repairs on Linux

## Done

- The owner sent the repaired commit, `90d4f7e`. All five repairs hold on Linux, and nothing that was tried got worse ([EXP-0106](../06-experiments/EXP-0106-constellation-repair-linux.md)).
- One small gap is left, T6, and one sentence in a contract that says too much. Both are reported to the owner.
- No code of Chronos changed, and nothing was changed in Constellation.

## Learned

- **A trial finds only the faults it can cause.** The trials for ADR-0075 never let `wait` itself fail with too little memory. Constellation asked what happens then, and found memory that was freed while in use.
- **Check the new rule first when it reports hundreds of failures.** Two of the new rules were wrong, not the program.
- **A line in the output that nobody explained is not "all right".** The trial with the CPU backend printed "leak" 40 times. It was the same before the repair, and it is what should happen when a device hangs for good. But that had to be looked up.
- **A full disk looks like failing tests.** Three failed for that reason, and the whole suite was run again.

## Next

The owner decides on the merge and on K1.

## AI assistance

Claude Code did the tests and wrote the record. No other agent has reviewed it.
