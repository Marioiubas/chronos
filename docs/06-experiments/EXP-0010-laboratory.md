---
title: "EXP-0010 — Laboratory: headless parity, real window, and test strength"
type: experiment
status: verified
created: 2026-10-20
updated: 2026-11-04
tags: [chronos]
---

# EXP-0010 — Laboratory: headless parity, real window, and test strength

## Question and hypothesis

Does the v0.5 laboratory ([ADR-0010](../05-decisions/0010-swing-laboratory.md))
keep the simulation deterministic and separate from the UI, and does the real
window work?

- **H1 (headless parity):** every lab run replays from its recorded script to the
  identical trace and view. This covers runs driven in code, through the
  controller, and through the real window with wall-clock Play.
- **H2 (separation):** the UI cannot reach simulation objects. All button logic is
  testable without a display.
- **H3 (real window):** on a display, mouse and keyboard controls change the run as
  intended, and the screen shows the expected states.
- **H4 (test strength):** every non-equivalent single-edit mutant of the new code
  fails `test`.

Counterexamples: a script that replays to a different trace or view; a UI source
that compiles against `consensus`, `network`, or `simulation`; a control that
does not do what its button says; a surviving non-equivalent mutant.

## Method and controls

- **Tests** (all run by `verify`):
  - `LabScriptTest`, `LabSessionTest`, `ClusterViewTest` (headless);
  - `LabControllerTest` (no Swing);
  - `LabPanelTest` (Swing on the Event Dispatch Thread, painted into images);
  - `LabCommandsTest`, `CommandLineTest`.
- **Packaged fixture:** `script src/test/fixtures/lab-session.script`, compared
  twice with `lab-session.trace`.
- **Architecture rules:** one scratch copy per injected violation:
  - a `chronos.network` import in a `ui` class;
  - `Thread`, `java.nio`, and `HashMap` in `ui`;
  - `javax.swing` in `visualization`;
  - and a control copy that mentions the forbidden names only in a comment.
- **Real window:** [`tools/LabWalkthrough.java`](../../tools/LabWalkthrough.java)
  under `xvfb-run -a -s "-screen 0 1440x960x24"`. `java.awt.Robot` moves and
  clicks the mouse and types on the keyboard; Play runs on wall-clock time.
  Steps:
  1. Open the window and take a screenshot.
  2. Play for about 4 s, then Pause; screenshot.
  3. Click n1, type `x=1`, Send to leader, then +10; screenshot.
  4. Click n1, Ctrl-click n2, Partition, Play for about 7 s, Pause; screenshot.
  5. Heal, then +10 three times; screenshot.
  6. Save the script. Replay it headlessly and compare the views: nodes,
     partition, in-flight messages, and the last 200 trace lines.
- **Mutation probe:** 49 single-edit mutants plus a control, on a clean worktree
  separate from the working tree:
  - Z1–Z24: session, script, and read model;
  - U1–U20: controller, panel, and canvas;
  - A1–A5: commands.

  Earlier milestones' mutants were not re-run: no main source in `core`,
  `simulation`, `network`, `consensus`, or the earlier `app` scenarios changed
  since `6e9483a` (`git diff --stat` was empty), and tests were only added.

## Reproducibility record

- **Environment:** 2026-10-20, Claude Code cloud session, Ubuntu 24.04.5 LTS,
  Linux 6.18 x86_64, Eclipse Temurin 25.0.4.1+1. Xvfb from the base image, no
  window manager.
- **Revisions:**
  - `71fedc7`: walkthrough and first probe;
  - `d3f9e41`: survivor tests and re-probe;
  - the final gate is recorded in [verification](../01-project/verification.md).
- **Fixtures:** `lab-session.script` SHA-256 `f8146ce9…d77c`;
  `lab-session.trace` (612 lines) `ad43e1c9…c79c`.
- **Walkthrough output:** screenshots, `walkthrough.script` (SHA-256
  `833cd7fb…672a`), and `walkthrough.log` were saved in session scratch space and
  not committed, because they are generated output. Re-run the command above to
  regenerate them.

## Observations

**Real window (H3), from `walkthrough.log`:**

| Step | State reported by the window |
|---|---|
| After Play for about 4 s | t=41, leader n1 |
| `x=1` to the leader, then +10 | t=51, leader n1; the inspector shows `x=1` committed at index 2 |
| Partition n1,n2, Play for about 7 s | t=117, leader n5 (term 2) while n1 still leads term 1 on its side; the cut links are dashed red; `partitioned` drops appear in the event log |
| Heal, then +30 | t=147, leader n5; all five nodes on term 2 with 3 entries, all committed |

The recorded script:

```text
# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0
t=41 command n1 x=1
t=51 partition n1,n2
t=117 heal
t=147 end
```

How many ticks 4 s of Play covered (41) depends on wall-clock time, which is why
the script records ticks, not seconds. **Parity: the headless replay gave the same
view as the window (`true`)** (H1 for the real-window path). The screenshots
were checked by eye: role colors, the selection rings (including the two-node
Ctrl-click selection), the inspector log, and the event log scrolled to the end.

**Fixture script, checked by hand:**
- n1 leads term 1 from t=27, and `x=1` commits.
- The partition at t=50 isolates n1 with n2. n1 accepts `lost=1`, which can
  never commit.
- The 3-node side elects n5 for term 2 at t=71. n5 accepts `y=2` at t=100 and
  crashes at t=110.
- After the heal at t=120, n3 wins term 3 at t=132. It holds `y=2`, because n3
  and n4 acknowledged it before the crash. n5 recovers at t=150.
- All final logs read `1:noop,1:x=1,2:noop,2:y=2,3:noop`. `lost=1` is in none,
  and `invariants=ok`.

**Separation (H2):** each injected violation was rejected with its file and the
forbidden name. The comment-only copy passed (42 deterministic and 7 UI sources).
The first headless `render` found a real bug before any test did: a `paint` call
inside the anonymous `JComponent` resolved to the component's own inherited
method and recursed until the stack overflowed (see
[design decisions](../03-java-oop/design-decisions.md)).

**H4, mutation probe:**

| Revision | Mutants | Killed by `test` | Survivors |
|---|---|---|---|
| `71fedc7` (150 cases) | 49 | 42 | Z8, Z9 (equivalent), Z19, U15, U19, A2, A5 |
| `d3f9e41` (153 cases) | 49 re-run in full | 48 (every non-equivalent mutant) | None; Z9 no longer applies (its code was removed) |

| Mutant | Defect | Why it survived | Test that now kills it |
|---|---|---|---|
| Z8 | Rewind drops an action exactly at the rewind tick | No rewind landed on an action's tick | `rewindReexecutesAndDropsLaterActions` rewinds to t=50, where the partition happened |
| Z19 | Message progress not clamped to 1 | Only jitter keeps a message in flight beyond its latency; the read-model tests used fixed latency | `progressStaysAtOneWhileJitterDelaysAMessage` |
| U15 | Candidate drawn in the follower color | The test compared pixels with the mapping under test, and no candidate existed at t=30 | `eachStatusHasItsOwnColorAndCutsSeparateSides` uses fixed colors at t=24 |
| U19 | Partition cut inverted | The cut drawing was untested | Same test, through the extracted `isCut` rule |
| A2 | `render` no longer selects the leader | Only the image size was checked | `picturesSelectTheCurrentLeader` (via `controllerFor`) |
| A5 | `script` accepts extra arguments | No test passed two | `CommandLineTest` |

Equivalent: **Z9**, the "apply at the current tick" guard inside the private
`apply`. Both callers already stamp actions with the current tick, so the guard
was unreachable, and it was removed in `d3f9e41`.

## Analysis and limitations

H1 and H2 are supported for these runs; H3 is supported on a virtual display.
H4 is supported after one round: 48 of 48 non-equivalent mutants are killed by
`test`, and none was caught only by `verify`.

Lessons:
- **A circular check proves nothing.** Comparing a pixel with `colorOf(status)`
  cannot catch a wrong `colorOf`.
- **Equivalence classes matter for rendering too.** Fixed latency never shows the
  jitter case.
- **Running the real program early** (here, `render`) finds bugs that unit tests
  of the parts do not.

Limits:
- **Not a physical screen.** Xvfb is a virtual display with no window manager, so
  there are no window decorations; fonts and anti-aliasing differ between
  machines. A student run on a real desktop is still to do.
- **The walkthrough duplicates the canvas layout formula** to know where to
  click; if the layout changes, it must change too (it would fail visibly).
- **No usability or accessibility review.** The colors were not checked for
  color-blind contrast.
- **The "timeline" is the event log plus rewind**, not a graphical time axis.
  (2026-11-04: v1.26 added one, [ADR-0037](../05-decisions/0037-time-axis-in-the-laboratory.md);
  this record stays as it was run.)
- **Cost is not measured.** Rebuilding a view is O(trace length) and rewind
  re-executes from tick 0; neither was measured on long runs. Fine at hundreds
  of ticks, as observed, with no benchmark claim.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-20 | `71fedc7` | Walkthrough parity true; 42/49 mutants killed; 6 non-equivalent survivors |
| 2026-10-20 | `d3f9e41` | 3 tests added and 3 extended; all 49 mutants re-run; 48/48 non-equivalent killed; Z9 removed as unreachable |

[Methodology](methodology.md) · [ADR-0010](../05-decisions/0010-swing-laboratory.md)
