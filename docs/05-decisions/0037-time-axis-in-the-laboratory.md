---
title: "ADR-0037 — A time axis in the laboratory (v1.26)"
type: adr
status: accepted
created: 2026-11-04
updated: 2026-11-04
tags: [chronos]
---

# ADR-0037 — A time axis in the laboratory (v1.26)

## Context

The ninth of the eleven milestones the owner chose after v1.17 ("okay go ahead with candidates 1-11 in order"): "a
graphical time axis in the laboratory beside the event log and rewind".

The v0.5 row of the roadmap asked for "a Swing/AWT laboratory, inspector, timeline, controls". The laboratory
([ADR-0010](0010-swing-laboratory.md)) has an event log and rewind; the status note says so among what is not claimed:
"Its 'timeline' is the event log plus rewind, not a graphical time axis."

What already holds, and must keep holding:
- **Rewind is re-execution** (ADR-0010, item 10): "Rewinding to tick T builds a fresh session and replays the actions
  with tick ≤ T, then advances to T. Later actions are discarded (a new branch). This is reproducible rerun, not state
  restoration." Snapshots for rewind were "Deferred until runs are long."
- **Parity:** every control is an action at the current tick, recorded in the script and replayed headlessly to the
  same view ([ADR-0026](0026-lab-membership-controls.md)); the UI sees only the `visualization` read model and runs on
  the Event Dispatch Thread.
- **History from the trace:** the experiment timeline ([ADR-0014](0014-time-series-metrics.md)) "replays the trace's
  observations and faults into each node's state" and samples it "at the end of every tick ..., after all events of the
  tick", with "no extra hooks in the simulation".

The dissertation explains Raft with timelines drawn to scale, for example: "Figure 9.1: Timeline of a typical election
when no split vote occurs. The first candidate to time out successfully collects votes and completes the election (other
elections may not be so fortunate). The figure is drawn to scale ..." (Ongaro 2014, p. 119), and "Figure 4.8: Timeline
for a configuration change using joint consensus. Dashed lines show configuration entries that have been created but not
committed, and solid lines show the latest committed configuration entry." (p. 44). The laboratory can draw such a
timeline from a real run, and let the student go back to any tick of it. The axis marks membership changes; it does not
draw configurations (see Alternatives).

## Decision

### The model

1. **`visualization.TimeAxis`**, an immutable record built from a run's trace and recorded actions only, with no UI
   type and no new hook in the simulation:
   - for every server (the members, then the spares), **spans**: maximal runs of ticks at whose end the server had the
     same status and term. A crashed server is `DOWN` (keeping its term) from its crash to its recovery; otherwise it
     has the role and term of its latest `RaftState` note. These are the statuses of the cluster canvas;
   - **cuts**: the ticks at whose end a partition held, with its side;
   - the recorded **actions**, at their ticks;
   - **marks**: one for each trace note of a closed list, on the lane of the node that noted it: a transfer started or
     aborted; a membership change started, committed, or aborted; a snapshot taken or installed; a write held for the
     one before it (ADR-0028) or a read held below what its client has seen (ADR-0036); a command, transfer, or
     membership change refused; a client's write completed or read answered; an operation abandoned; a session opened
     or lost. No other note makes a mark.
2. **Queries at any tick:** a server's status and term; the leader by the laboratory's rule (the up server leading the
   highest term); the cut side; a one-line description of the tick. **`format()`** prints the axis as text, the
   `chronos-axis/1` format of the `axis FILE` command.

### The window

3. **`ui.TimeAxisCanvas`**, under the cluster canvas and above the event log, always visible: a row of actions, a lane
   per server (its region letter in its label under ADR-0035), a network row, a lane per client, and the marks; a
   ruler; the current tick as a black line at the end of its tick. A readout under it describes the tick under the
   pointer, or the current tick; a tick of the recording ahead (item 5) is described with `ahead` in front. The event
   log and the script keep six rows instead of nine. Beyond ten lanes the axis scrolls, and the window is clamped to
   the screen's usable area.
4. **Scale.** By default the axis shows the whole run, at least 100 ticks. Zoom in shows the largest of 20, 40, 80, ...
   ticks below the whole run, then half as many, down to 20, around the current tick; zoom out undoes it. Where a pixel
   column covers several ticks, statuses are drawn followers first, then down, leader, pre-candidate, and candidate, so
   a one-tick election stays visible.

### Clicking, and rewind

5. **A click moves the run to the clicked tick.** Back: the session is re-executed up to that tick from the run it was
   in, exactly as ADR-0010's rewind (actions at or before the tick kept), and **that run is kept as a recording ahead**,
   drawn faded beyond the current tick. Forward: the session continues along the recording, applying its actions at
   their ticks (`LabSession.follow`), and then, past the recording's end, advances without actions. Without a
   recording, a click right of the current tick runs the run on to it, as +10 would.
6. **Step, +10, and Play follow the recording ahead** while there is one; at its end it is dropped. **A control** (any
   action), **Rewind 10, and Reset start a new branch** and drop it, and the message says so ("the run ahead was
   dropped"); a control refused before it is recorded keeps it. Rewind 10 keeps ADR-0010's meaning exactly: ten ticks
   earlier, without what followed.
7. **Nothing about clicks is recorded.** The script is always the session's: the kept actions and the current tick, as
   after ADR-0010's rewind. Parity is unchanged: the script replays headlessly to the view the window shows. Without a
   click on the axis there is never a recording, and every control behaves as before.
8. **`LabSession.follow(run, tick)`** continues a session along a recorded run it is the beginning of (the same setup,
   its actions the run's first, the run's others no earlier than now), advancing to each later action, applying it,
   and advancing to the tick; `replay` is `follow` from tick 0, with the same calls in the same order.

### Commands and the experiment

9. **`axis FILE`** prints the time axis of a script's replay as text. **`axis-check PLAN [DIR]`** runs every run of a
   plan of lab scripts one tick at a time and compares the axis of the finished run with the view at the end of every
   tick, and compares the run with its replay in one jump; then from every 25th tick, every action's tick, and the tick
   before it, it goes back with the laboratory's own controller as a click does, steps once along the recording, clicks
   the run's end, and compares. One row per run, printed, or written with provenance to `NAME-axis.csv`.
10. **EXP-0041, pre-registered:** the axis agrees with the view at every tick, and the way back leads to the same run,
    across seven lab scripts and four conditions on held-out seeds, with a control that the comparison resolves one
    tick.

## Alternatives

- **A click that rewinds and discards** (ADR-0010's Rewind to a chosen tick). Simplest. But the first click back would
  erase the axis beyond it, so the axis could not be used to look at the past and come back, which is what a timeline
  is for. The recording ahead keeps ADR-0010's rule for the session and the script and adds only what a click left
  behind.
- **A preview cursor:** the session stays at the end and the window shows a replay of the past. The script and the view
  would then describe different ticks, and parity would need a second rule. Rejected.
- **Snapshots of state for a fast rewind** (ADR-0010's deferred alternative). Every protocol object would need deep
  copies. A click back re-executes a lab run of a few hundred ticks in tens of milliseconds; still deferred.
- **Per-tick arrays** like the experiment timeline, instead of spans. Spans are smaller, map to rectangles, and answer the
  same questions. `experiment.Timeline` is reachable from `visualization` but measures series, not statuses; the axis
  repeats its replay rule in a few lines rather than bending it.
- **Messages on the axis** (a sequence diagram): hundreds per hundred ticks; the event log and the canvas show them.
- **Lanes for commit indexes, log lengths, membership, or configurations:** the inspector shows them at the current
  tick; the axis marks the membership changes.
- **Hiding a status that lasts less than a pixel,** or sampling the last tick of each column: elections would vanish
  from long runs. The drawing order keeps them.
- **Recording clicks in the script:** a script is the input of a run; a click chooses which run to look at.
- **The axis in a tab beside the event log:** it would hide the axis while the log shows. A window that grows with
  every lane: it would not fit a laptop screen; the axis scrolls beyond ten lanes instead.

## Consequences

- `visualization`: `TimeAxis`; `LabSession.follow`. `ui`: `TimeAxisCanvas`; `LabController.goTo`, `axis()`,
  `aheadTo()`; the panel's axis, readout, and zoom; `LabWindow` clamps the frame to the screen. `app`: `axis` and
  `axis-check`, and `ScenarioCatalog.onRun`, the script a plan's run replays, shared by both. The architecture rules are
  unchanged; the engine, the trace, the script format, and every plan are unchanged.
- **Limits:**
  - A click back re-executes from tick 0, so its cost grows with the tick clicked (ADR-0010). The event budget of one
    advance (1 000 000 events) bounds each advance between two recorded actions of a click: a run of a few hundred
    thousand ticks without actions can refuse a long click, visibly.
  - The recording ahead lives in the window only; it is not saved, and the script tab shows the current branch.
  - The axis is rebuilt from the whole trace at each refresh.
  - A column of pixels shows one status; zoom in to see every tick.
  - Marks say what the trace noted, not why; a client's lane shows only marks.
  - The axis shows the run that was executed, not runs that could have been.
  - The window is about 120 pixels taller than before (the axis and its readout; the event log lost three rows). It is
    clamped to the screen's usable area, where the cluster canvas shrinks, and the axis scrolls beyond ten lanes.

## Validation

- **Read model:** spans, cuts, marks, leaders, sides, and descriptions of the four lab fixtures, read by hand from their
  traces; every kind of mark; edge cases (a crash at tick 0, two notes in one tick, a partition healed in its tick, one
  replaced by another, a recovery); explicit failures; the axis against the view at every tick of the fixtures.
- **`follow`:** in steps it is the replay; it refuses a run it does not begin; a script with actions at tick 0 replays.
- **Controller:** a click back keeps the recording; a click ahead gives back the same view and script; steps re-apply a
  recorded crash; a refused control keeps the recording, an applied one drops it; Rewind and Reset drop it and say so.
- **Panel:** pixels of lanes, cuts, actions, marks, the faded recording, and the current tick at five pixels a tick;
  the drawing order in a compressed column; clicks and the readout; zoom windows; the axis's height bounded at ten
  lanes.
- **Fixtures in `verify`:** `axis` on four lab scripts and `axis-check` on a plan of them, checked by hand.
- **The walkthrough** clicks the axis back and forward under Xvfb, with parity and the saved-header round trip.
- **A mutation probe** and **EXP-0041**.

## Relationships

Extends [ADR-0010](0010-swing-laboratory.md) (rewind as re-execution, parity) without changing its rewind, and applies
[ADR-0014](0014-time-series-metrics.md)'s end-of-tick rule to the laboratory. Composes with
[ADR-0026](0026-lab-membership-controls.md) (spares have lanes), [ADR-0035](0035-servers-in-regions.md) (region letters)
and [ADR-0036](0036-reads-that-follow-what-a-client-has-seen.md) (held reads are marks).
