---
title: "EXP-0041 — The time axis: does it show the run, and does the way back lead to the same run?"
type: experiment
status: verified
created: 2026-11-04
updated: 2026-11-10
tags: [chronos]
---

# EXP-0041 — The time axis: does it show the run, and does the way back lead to the same run?

## Question

[ADR-0037](../05-decisions/0037-time-axis-in-the-laboratory.md) gives the laboratory a time axis: each server's status
and term at the end of every tick, the partitions, the actions, and marks, read from the run's trace. A click on it
moves the run to a tick: back by re-executing the run (ADR-0010's rewind), keeping the run left as a recording; forward
by re-executing the recording. A student will point at the axis to say what happened, and click it to look at a moment
and come back. Two questions:
1. **Does the axis show what happened?** At the end of every tick, does it give every server the status and term the
   laboratory's view showed at that tick, the same leader, and the same cut?
2. **Does the way back lead to the same run?** Going back to a tick with the laboratory's controller, is the view the
   one the run showed there; and coming forward again along the recording, are the script, the view, and the time axis
   the run's?

## Scenarios

Seven lab scripts: four written for this experiment (in [data](data/)), each recorded at seed 0, and three committed
earlier, each replayed by a plan with each run's seed and conditions:
- [exp-0041-faults.script](data/exp-0041-faults.script): every server control (commands, a partition and its heal, two
  crashes and recoveries, a named and an automatic transfer, a clock set to 500), no option;
- [exp-0041-guarded.script](data/exp-0041-guarded.script): the same actions with PreVote, CheckQuorum, the vote lease,
  and a lease bound of 1200;
- [exp-0041-clients.script](data/exp-0041-clients.script): three clients with serializable reads, a window of 2, FIFO
  order, `seen=on`, sessions with a timeout of 60 and at most two open, servers in regions `abbaa` with far 6, snapshots
  every 8 entries sent in chunks of 2, the anchor, and read batching; a client cut off past its timeout, a server crashed
  and recovered;
- [exp-0041-membership.script](data/exp-0041-membership.script): a spare added, two members removed (the second the old
  leader), a crash and recovery, an automatic transfer, an addition that may abort; the vote lease and snapshots every 4;
- [exp-0030-recorded-leasevote.script](data/exp-0030-recorded-leasevote.script) (EXP-0030), a spare added and a member
  removed;
- [writes-every-10.script](data/writes-every-10.script) (EXP-0035), a client writing every 10 ticks to t=400;
- [elections-long.script](data/elections-long.script) (EXP-0035), no action, 800 ticks.

At seed 0 (`axis` and `script` on each new script): **faults** — n1 leads term 1 and n4 term 2 on the majority side; the
named transfer hands n4's leadership to n1 (term 3, from t=176) and the automatic one n1's to n2 (term 4, from t=206);
n2 crashes while leading at t=240 and n4 leads term 5 from t=256. **guarded** — pre-candidates; CheckQuorum steps n1
down at t=91 on the cut side and n4 at t=128 once n3 is down; both transfers are refused (`NOT_LEADER`); n5 leads term 3
from t=161. **clients** — one leader (n1, term 1) for the whole run; sessions open and one is lost (at most two stay
open for three clients); nine operations done and three abandoned; five snapshots taken (n1 at t=101 and n3, n4, n5
at t=109, all at index 8; n1 again at t=251 at index 16) and one installed at the recovered n2 (t=185). **membership** —
the spare added, n2 removed, n1 crashed and recovered, n3 hands over to n4, n4 removes n1, and its addition of n2 aborts
with the leadership (`add n2 aborted (LEADERSHIP_LOST)` at t=234). Invariants hold in all four. On other seeds other
servers lead, so many of these controls are refused there: every refusal is a mark, and the hypotheses do not depend on
which controls apply. No script action can be refused by the laboratory itself on any seed: crashes, recoveries, and
heals depend on the actions only, every client write is distinct (reads may repeat), and the clock rate 500 is outside
every drawn rate (1000 ± 300 at most).

Conditions: jitter 0, 2, and 1, without loss, and jitter 1 at 100‰; the first three with drift 0 and a fourth, jitter 1
without loss, with drift 300 (every server's clock drawn from 1000 ± 300 per thousand). Seeds 101–200: 2800 runs.

## Mechanisms, derived before the hypotheses

- **The view and the axis read the same facts from two places.** At the end of a tick the view shows a server `DOWN` if
  the network has it crashed, else the role and term its live node holds; the axis replays the trace: crashes and
  recoveries (traced when the network applies them) and the server's latest `RaftState` note. They agree at every tick
  exactly when every change of a role or term is noted by the end of its tick. A server notes its state at the end of
  its start, every timer, and every Raft message, and afresh on recovery. Three kinds of handling end without a note:
  inputs (commands, transfers, membership changes, catch-ups), client messages, and a vote refused under the vote lease
  (before any newer term is adopted). None of them changes a role or a term: the only step-down within their reach, a
  leader outside its committed membership, would need the leader to commit alone a configuration without itself, which
  cannot be a majority of that configuration. So H1 should hold.
- **The leader and the cut are rules on the same facts:** the up server leading the highest term (the laboratory's
  rule); the side of the last partition or heal.
- **Re-execution performs the same calls in the same order** (ADR-0010): a run drains its queue in (time, sequence)
  order however its advances are split, and a control is scheduled after its tick is drained. So stepping and jumping
  give one trace (H2), and a click back, a step, and a click forward give back the original run's script, view, and
  time axis (H3; the whole trace is compared in H2). The event budget
  (1 000 000 events for each advance between two recorded actions) is far above any run here: a whole development run
  processed at most 1 934 scheduler events.
- **What one tick late looks like (C2):** if the axis agrees with the view at every tick, then comparing the axis at
  t − 1 with the view at t disagrees for a server exactly at each tick where one of its spans starts after tick 0: as
  many times as its spans minus one. Summed over the servers: spans minus servers. **C2 holds whenever H1 does, by this
  arithmetic.** It is not evidence that the runs reach the paths where a change could go unnoted; it shows that the
  comparison is live and resolves one tick, so that a comparison counting nothing cannot pass H1.

### Power, known before registration

Whether H1 can fail on these runs at all was measured on development seeds with deliberately broken builds (scratch
only, never committed; by the plan's auditor, and repeated by the builder at the build's revision with the same
counts): three `RaftNode` variants, each compiled in front of the build's classes, through `axis-check` on this plan
with `seeds 1-10` (280 runs). Not part of the result.

| Variant | Runs with `status_mismatches` > 0 (each also `leader_mismatches` > 0) | `jump_equal` ≠ 1 or `return_mismatches` > 0 |
|---|---|---|
| none | 0 of 280 | 0 |
| P1: no note at the end of a Raft message's handling | 280 of 280 | 0 |
| P2: a leader handed a named transfer request (`TransferLeadership`) steps down on the input, without a note | 17 of 80 transfer-script runs (faults 5 of 40, guarded 12 of 40); 0 elsewhere | 0 |
| P3: a leader whose log holds more than 6 entries steps down on a client request, without a note | 73 of 80 client-script runs (clients 33 of 40, `writes-every-10` 40 of 40); 0 elsewhere | 0 |

So H1, as registered, catches the failure the first mechanism worries about on both paths that end without a note: an
input and a client message. Its coverage of the input path depends on whether a scripted control applies on a seed: the
named transfer starts only where its sender leads, in 95 of the 400 development runs of the faults script and 115 of the
guarded one (a transfer of either kind starts in 183 and 175; the build audit's count). H2 and H3 are blind to these variants, as they should be:
they test re-execution, not notes.

## Development runs

(Seeds 1–100, the plan with `seeds 1-100`, at the build's revision; not part of the result.) All 2800 runs had 0
violations, 0 status, leader, and side mismatches over 1 066 800 ticks and 5 574 800 server-ticks, `jump_equal` 1, and
0 mismatches at 108 800 return points (2 400 of them at a run's last tick, where a click moves nothing and only the
view kept there is compared); `shifted_mismatches` equalled spans minus servers, and was above 0, in every run.
Spans per run ranged from 11 (`elections-long` and `writes-every-10` without loss: the first election only) to 65 (the
guarded and membership scripts); marks from 0 (`elections-long`) to 39 (`writes-every-10`, one per completed write).
The tables equal, row for row, the planner's at the prototype's revision (whose return points used the session's calls
rather than the controller) and, for seeds 1–10, the plan auditor's.

## Hypotheses, committed before any held-out run

- **H0 (valid runs):** `violations` is 0 in all 2800 rows of `exp-0041-runs.csv`.
- **H1 (the axis shows the run):** in all 2800 rows of `exp-0041-axis.csv`, `status_mismatches`, `leader_mismatches`,
  and `side_mismatches` are 0. Counterexample: one server at one tick of one run with another status or term on the
  axis than in the view, or one tick with another leader or cut.
- **H2 (steps or one jump):** `jump_equal` is 1 in every row. Counterexample: a run stepped one tick at a time whose
  trace or final view differs from its one-jump replay.
- **H3 (the way back):** `return_mismatches` is 0 in every row. Counterexample: one return tick of one run where the
  laboratory's controller, clicked back to it, shows another view than the run showed there, or, after a step along the
  recording and a click at the run's end, has another script, view, or time axis than the run, or still keeps a
  recording.
- **C1 (the runs are unchanged, a control):** at the registered revision, `report` on EXP-0030's committed plan writes
  `exp-0030-runs.csv` and `exp-0030-summary.csv` equal to the committed files below their provenance lines.
- **C2 (the comparison resolves one tick, a control):** in every row, `shifted_mismatches` equals `spans` minus the
  servers (5, or 6 for the two scripts with a spare), and is above 0. It holds whenever H1 does (see Mechanisms).

## Method and controls

- **Plan:** [exp-0041.plan](data/exp-0041.plan), seeds 101–200, 2800 runs. Two commands at the registered revision from
  a clean worktree: `java -jar build/chronos.jar report docs/06-experiments/data/exp-0041.plan OUT` (H0: the run and
  summary tables and a `leader_terms` chart) and `java -jar build/chronos.jar axis-check
  docs/06-experiments/data/exp-0041.plan OUT` (H1–H3, C2: `exp-0041-axis.csv`, one row per run in plan order, with the
  run's identity: scenario, seed, jitter, loss, drift).
- **What a row measures:** each run is executed one tick at a time; at the end of every tick the view's statuses, terms,
  leader, and cut are kept; the axis of the finished run is compared with them at every tick (`*_mismatches`) and one
  tick late (`shifted_mismatches`); the run is replayed in one jump and compared, trace and view (`jump_equal`); from
  every 25th tick, every action's tick, and the tick before it (`returns`), a `LabController` over the run goes back to
  the tick as a click does, steps once along the recording it keeps, and clicks the run's end; the view at the tick and
  the script, view, and time axis at the end are compared, and no recording may remain (`return_mismatches`). The
  comparison of `jump_equal` takes the one-jump run as an argument, and a test gives it another run (0); the comparison
  of returns takes the script, view, and axis it expects as arguments, and a test gives it another of each, one at a
  time (every return point counted).
- **C1:** `report docs/06-experiments/data/exp-0030.plan OUT`, compared below the provenance line with the committed
  `exp-0030-runs.csv` and `exp-0030-summary.csv` (EXP-0030's seeds were published with its result; this repeats no
  new held-out run).
- **The run:** the plan, the scripts, and these hypotheses are committed and pushed before the held-out run; the
  datasets are committed separately, with the provenance line naming the revision.

## Results

Run on 2026-11-10 from a clean worktree at the pre-registration commit `3440a48` (pushed before the run), with
Eclipse Temurin `25.0.4.1+1-LTS` on Linux 6.18, source digest `61db84e8…`. 2800 runs; datasets committed as
`9078540` ([runs](data/exp-0041-runs.csv), [summary](data/exp-0041-summary.csv), and
[axis](data/exp-0041-axis.csv)). C1's two diffs were run first and were empty. The hypotheses were then read with a
scratch script that applies each one as written.

| Hypothesis | Verdict | What the data show |
|---|---|---|
| H0 | Supported | 0 violations in all 2800 runs |
| H1 | Supported | 0 status, leader, and side mismatches in all 2800 rows, over 1 066 800 ticks and 5 574 800 server-ticks |
| H2 | Supported | `jump_equal` 1 in every row: each run stepped one tick at a time gave the trace and final view of its one-jump replay |
| H3 | Supported | 0 mismatches at 108 800 return points: at each, the controller clicked back showed the view the run showed there, and after a step along the recording and a click at the run's end the script, view, and time axis were the run's, with no recording left |
| C1 | Supported | `report` on EXP-0030's committed plan at `3440a48` gave `exp-0030-runs.csv` (600 runs) and `exp-0030-summary.csv` equal to the committed files below the provenance line |
| C2 | Supported | `shifted_mismatches` equalled spans minus the servers (5, or 6 for the membership script and the recorded lease-vote script), and was above 0, in every row |

**Reported as found, with no prediction:**
- **Spans per run** (one status and term per server): 11 to 66, from 11 (`elections-long` and `writes-every-10`,
  the first election only, under every condition) to 66 (the guarded script); by script, faults 21–57, guarded 22–66, clients 13–48, membership 14–63,
  recorded lease vote 12–46, `writes-every-10` 11–22, `elections-long` 11–35.
- **Marks per run:** 0 (`elections-long`) to 39 (`writes-every-10`, one per completed write); clients 3–30,
  membership 7–19, the others 2–6.
- **Return points by script:** faults and guarded 13 600 each, clients 14 800, membership 11 600, recorded lease vote
  6800, `writes-every-10` 35 200, `elections-long` 13 200. The ticks, server-ticks, and return points equal the
  development run's, as they must: every run of these scripts ends at its script's end tick.

**What this does not show.** Seven scripts at seed-drawn timings and four conditions; the axis agrees with the view
because every change of a role or term is noted by the end of its tick, which this run checks on these runs and does
not prove for code paths they never reach (the development power table shows three such omissions caught on these
scripts, two of them only where a scripted control or a client message reaches them); a click back re-executes from tick 0, so its cost grows with the tick; finite seeded runs, not a
proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-11-04 | — | Planned; hypotheses committed before the first run |
| 2026-11-10 | `70fce25` | Pre-registered: the record with the build audit's wording (`8d0e6e1`), the plan, and its four scripts, pushed before any run on seeds 101–200 |
| 2026-11-10 | `3440a48` | Run on seeds 101–200 from the pre-registration commit (datasets `9078540`): H0–H3, C1, and C2 supported |
