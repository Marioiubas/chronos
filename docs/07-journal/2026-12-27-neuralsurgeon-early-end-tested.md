---
title: "2026-12-27 — NeuralSurgeon's repair for runs that end early, tested"
type: journal
status: verified
created: 2026-12-27
updated: 2026-12-27
tags: [chronos]
---

# 2026-12-27 — NeuralSurgeon's repair for runs that end early, tested

## Done

- `c19281c` tested on Linux ([EXP-0097](../06-experiments/EXP-0097-neuralsurgeon-early-end-linux.md)). T13 holds in 2,133 random loops. T14 holds for the two cases that were reported.
- A [fifth request](../06-experiments/neuralsurgeon-fifth-request.md) with two small remains, T15 and T16.

## Learned

- **A look and a write are two steps.** Between them the run can end. A second look before the write makes the gap small and does not close it. Not writing at all closes it.
- **A control showed that my own measurement was wrong.** The first count of the gap gave 0 for the older commit too, where the fault was known to be common. The analysis had gone on after the run's end and had put things right.
- **A repair can move a fault to a reader.** The missing file is right now, but one of its readers takes "missing" for "nothing found".

## Next

NeuralSurgeon's T15 and T16, then a model of the repaired commit and N2, on the owner's word.

## AI assistance

Claude Code made the trials and the records. Another session wrote the repair.
