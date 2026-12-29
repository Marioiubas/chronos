---
title: "2026-12-29 — The NeuralSurgeon campaign has run"
type: journal
status: verified
created: 2026-12-29
updated: 2026-12-29
tags: [chronos]
---

# 2026-12-29 — The NeuralSurgeon campaign has run

## Done

- N4 of ADR-0073: 2,220 runs of the real program, once, all of them count ([EXP-0104](../06-experiments/EXP-0104-neuralsurgeon-campaign-runs.md)).
- At `afa2700` no check failed. At `6f4e202` 42 of 43 predicted failures were seen.
- Four scenarios do not agree with their predictions, six cases in all. They stay as they are.
- A test compares all runs again and expects exactly these differences.

## Learned

- **Three reviews and nobody asked whether a scenario can be done at all.** Ctrl-C within `scheduler.step()` needs a scheduler. The simulator and the harness both kept quiet.
- **A run can be valid by every rule and still not be the scenario.** The harness proves that each fault struck, but not that a training ended as it should.
- **A choice made for one purpose had a second effect.** The millisecond tick keeps the heartbeat away from the full disk, and the stop request too.
- **The rule about silent checks earned its place on the first day.** Without it 20 runs would have agreed about nothing.
- **Comparing the order of steps says more than comparing results,** and it costs little.

## Next

N5, on the owner's word: confirm each cause by a trial that removes it, an independent AI review, and the report.
