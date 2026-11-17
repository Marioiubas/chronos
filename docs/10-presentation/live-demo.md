---
title: "Live demonstration plan"
type: reference
status: accepted
created: 2026-10-20
updated: 2026-11-17
tags: [chronos]
---

# Live demonstration plan

About four minutes for slide 8 of the [deck](presentation-outline.md). Everything
uses the default cluster with seed 0, so the steps below give the same result
every time. They match [split.script](figures/split.script) and
[healed.script](figures/healed.script).

## Before the talk

- Run `java tools/Chronos.java verify` on the presentation machine, then
  regenerate the [figures](figures.md). Keep both open in another window.
- Start the window once to check the display and font size:
  `java -jar build/chronos.jar lab`. On a high-resolution projector, try
  `java -Dsun.java2d.uiScale=2 -jar build/chronos.jar lab`. For step 8, start
  it as `java -jar build/chronos.jar lab out=demo.run`.

## Steps

1. **Elect.** Press **+10** six times (t=60). Say first: "one node will win term 1
   and append a no-op". n1 turns into the leader; the inspector shows `1:noop`
   committed.
2. **Partition with the leader on the small side.** Press **+10** twice (t=80).
   Click n1, then Shift-click n2, and press **Partition**. The cut links turn
   dashed.
3. **Write to the cut-off leader.** Press **Step** until t=90 (or **+10**). With
   n1 selected, type `a=1` and press **Send to selected**. Ask: "will `a=1` ever
   commit?" Press **+10** a few times. n1's log grows, but its commit stays at 1,
   and n4 wins term 2 on the other side.
4. **Write to the majority.** At t=150, select n4, type `b=2`, and press
   **Send to selected**. Press **+10**. `b=2` commits on n3, n4, and n5. The
   picture now looks like `split.png`.
5. **Heal.** Press **+10** once more (t=170), press **Heal**, then **+10** three
   times (t=200). n1 hears term 2, steps down, and its `a=1` is replaced; every
   log ends `noop, noop, b=2`, as in `healed.png`.
6. **Replay.** Open the **Script** tab: every click is a line at a tick. Say:
   "replaying this text gives the same trace, headlessly", then show
   `java -jar build/chronos.jar script docs/10-presentation/figures/healed.script`
   in the terminal. Its last line shows `invariants=ok`.
7. **Optional: look back** ([ADR-0037](../05-decisions/0037-time-axis-in-the-laboratory.md)).
   On the time axis under the ring, click just left of the red cut on the
   network row (t=79). The run is re-executed to there: one leader, n1, and the
   run after it stays drawn faded ahead. Say: "this is re-execution, not a saved
   picture". Click the axis's right end: the window is back at t=200, as in
   step 5, with the same script.
8. **Optional: save and reopen** ([ADR-0039](../05-decisions/0039-replayable-runs-from-files.md);
   only if the window was started with `out=demo.run`). Press **Save run** in
   the inspector. In the terminal, `java -jar build/chronos.jar replay demo.run`
   prints `# replay match`: the file holds the setup and every click at its
   tick, plus the recorded trace to compare against, and replay rebuilds the
   run from the clicks, not from the trace (slide 15).
   `java -jar build/chronos.jar lab demo.run` opens it at tick 0 with the rest of
   the run ahead.

If the exact ticks drift (an extra Step), the story stays the same. Only the
leader of term 2 might differ; select whichever node leads the three-node side.

## Fallbacks

- **The window does not open, or the display is wrong:** show `split.png` and
  `healed.png`, and run step 6 in the terminal. No display is needed.
- **No laptop or JDK at all:** the figures and slides carry the argument; skip
  the live part and say so.
- **Something unexpected happens live:** say what you expected and what you see,
  and read the last line of the Events tab. Do not improvise new faults in
  front of the audience.

[Figures](figures.md) · [Rehearsal checklist](rehearsal-checklist.md)
