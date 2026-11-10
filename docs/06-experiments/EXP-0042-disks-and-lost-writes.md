---
title: "EXP-0042 — Disks: does persisting before answering keep Raft safe when the power fails, and what does it cost?"
type: experiment
status: verified
created: 2026-11-10
updated: 2026-11-10
tags: [chronos]
---

# EXP-0042 — Disks: does persisting before answering keep Raft safe when the power fails, and what does it cost?

## Question

[ADR-0038](../05-decisions/0038-disks-and-lost-writes.md) gives servers a disk whose writes become durable only at a
sync, `disk` ticks after the first unsynced write, and a crash that loses (or, with torn writes, tears) what was not
synced. Raft's rule is that persistent state is "Updated on stable storage before responding to RPCs" (Ongaro 2014,
Figure 3.1, p. 13). Two questions:

1. **Safety.** When every server loses power at once, right after a write commits or right after a leader is elected,
   do servers that answer before their writes are durable lose committed entries and elect two leaders of one term,
   and do servers that persist first never do, whether the crash loses all their unsynced writes or tears them?
2. **Cost.** How much later does a client's write complete when servers persist first, and how often does the rule
   leave a client unfinished when the disk is slow?

## Scenarios

- **`power-loss-writes`, `power-loss-election`** (the demo, ADR-0038 item 12): five servers, latency 2, timing 20-40/8,
  an exactly-once client writing `x=1` to `x=6` from t=40 (timeout 20); every server loses power one tick after the
  leader applies the third write (`writes`), or one tick after the first leader is observed (`election`), at t=150 at
  the latest, and gets it back 20 ticks later; the run ends at t=300.
- **`pipeline-1`, `pipeline-4`** (ADR-0022): an exactly-once client writing `x=1` to `x=16` from t=40 with 1 or 4 writes in
  flight, no fault, horizon 400.

Plans (seeds 101-200):
- [exp-0042-power.plan](data/exp-0042-power.plan): both power-loss scenarios × cluster lines `disk=2|4|8` ×
  {`persist=first`, `persist=later`} × {lost, `torn=on`} × conditions jitter 0 and jitter 1 (no loss): 4 800 runs;
  `metrics clients`, `sessions`, `disk`.
- [exp-0042-cost.plan](data/exp-0042-cost.plan): both pipeline scenarios × `disk=1|2|4` × {first, later} × EXP-0026's
  three conditions (jitter 0; jitter 2; jitter 2 with 50‰ loss): 3 600 runs; same metrics.
- [exp-0042-control.plan](data/exp-0042-control.plan): both pipeline scenarios without cluster lines, EXP-0026's
  conditions, `metrics clients` and `sessions`: 600 runs, exactly the rows of EXP-0026's committed
  `exp-0026-pipeline` for these two scenarios.

## Mechanisms, derived before the hypotheses

Latency 2 everywhere at jitter 0.

- **A follower acknowledging early loses the entry at the cut when `disk ≥ 4`.** In `writes`, the followers append the
  third write at some tick `t`, the leader commits it at `t + 2`, and the power fails at `t + 3`. A follower's sync is
  due at `t + disk` (its disk was clean); a sync due at the cut's own tick runs first (it was scheduled earlier). So the
  followers keep it at `disk = 2`, lose it at 4 and 8. The leader appended it at `t − 2` and keeps it while
  `t − 2 + disk ≤ t + 3`, so at 4 and not at 8.
- **Jitter only lengthens a trip,** so at `disk = 2` a follower's sync, due 2 ticks after it appends, still comes
  before the leader hears its acknowledgement, let alone before the cut: nothing committed is lost at any jitter.
- **So at jitter 0, answering early:** at `disk = 2` nothing committed is lost; at `disk = 4` the entry is on the old
  leader only, and is lost when one of the four followers (whose logs are equal and shorter) wins the next election; at
  `disk = 8` it is on no server, and the next leader's no-op takes its index in every run.
- **Votes, likewise.** In `election`, a voter grants at `t`, the leader is observed at `t + 2`, the power fails at
  `t + 3`, the voter's sync is due at `t + disk`: lost at 4 and 8, kept at 2. A second leadership of the term needs a
  candidate standing for that term again with three grants from servers that lost theirs; at 8 the first leader can
  lose its own term too and lead the term a second time.
- **Persisting first,** a server sends nothing while it has unsynced writes, a leader counts itself only for entries it
  has synced, and a candidate counts its own vote only once synced: nothing anyone learned is lost (ADR-0038, items 2
  to 4).
- **Torn writes** keep a prefix of each server's unsynced writes, drawn uniformly, so some servers keep the entry or the
  vote; a lost commit needs a server without it to win against the servers that kept it.
- **Cost of a write.** With one write in flight, persisting first adds the leader's sync before it sends the entry and
  one follower's sync before it acknowledges: `2·disk` per write, nothing overlapping. So for a run whose leader is
  elected before the client starts and whose writes are never retried, sixteen writes finish exactly `32·disk` later
  at jitter 0 (`8·disk` with four in flight: four writes appended, synced, and acknowledged together, four rounds of
  `2·disk`); on the other runs (a later first election, a retried write) "at least" rests only on the disk delaying
  every message and never advancing one.
- **Cost of holding every message** (ADR-0038, Consequences). A follower's gap between a steady leader's messages grows
  to at most heartbeat + `disk` + jitter: 8 + 8 + 1 = 17 ticks at `disk=8`, against the 20-tick minimum election
  timeout. An election waits for two syncs, the candidate's before its RequestVotes leave and each voter's before its
  grant does: 2·`disk` + 2·latency = 20 ticks at `disk=8`, the minimum timeout itself. At `disk=8` the scenarios
  therefore violate §3.9's timing requirement "broadcastTime ≪ electionTimeout" (pp. 27–28) on purpose: the first
  election comes late and is often split, and each write then takes `8 + 2·8 = 24` ticks at jitter 0, beyond the
  client's 20-tick timeout.
- **Answering early without a crash** sends the same messages at the same ticks as no disk at all: a server answering
  early never holds a message, counts itself and its vote at once, and its syncs send nothing. Only the `sync` timers
  are added. This is a property of the implementation, checked as a control (C2), not a finding about disks.

## Development runs

(Seeds 1–100, the three plans with `seeds 1-100`, through `report` with a jar built from a clean export of the
build's last code commit; not part of the result.) The run and summary tables of all three plans, and their 49 charts,
equal the planner's at the prototype's revision and the plan auditor's, below the provenance line.
- **Safety:** with the rule, 0 of 4 200 runs had a violation, a lost commit, a split term, a double vote, or a halt;
  in the `election` arms persisting first the cut caught unsynced writes in every run, none of them acknowledged:
  the new leader's no-op (with a client write it had just appended in 6 runs at disk 4 and 20 at disk 8), and at disk
  8, where 8 runs had no leader by the deadline, also candidates' own terms and votes (10 runs) and voters' new terms
  and votes (4 runs). No server halted in any run.
- **Without the rule, lost writes:** lost commits in 0, 65, and 100 of 100 `writes` runs at disks 2, 4, and 8 at jitter
  0 (0, 31, 99 at jitter 1); split terms in 0, 50, and 99 `election` runs (0, 16, 99). With torn writes: 13, 5, 19, 28
  lost-commit runs and 8, 0, 17, 17 split-term runs at disks 4 and 8 (jitter 0, 1, 0, 1), never more than with lost
  writes.
- **H3's clauses:** 0 runs with a violation, a halt, a lost commit, or a split term without a lost write; violations
  exactly when lost commits, split terms, or halts; all 74 split-term runs at disk 4 had a double vote, and 49 of the
  232 at disk 8 had none (a leader that lost its own term led it again).
- **Cost:** at jitter 0 the sixteen writes finished exactly `32·disk` later one at a time and `8·disk` later four at a
  time in 98, 90, and 33 of 100 runs at disks 1, 2, and 4, and never sooner (minimum exactly the bound in all 600
  runs; medians 32, 64, 130 and 8, 16, 34). With jitter the bound does not hold run by run (84 of 100 `pipeline-1` runs
  at disk 1 below 32 at jitter 2 without loss), which is why H5 is stated at jitter 0 only.
- **Liveness:** persisting first, the client did not finish by t=300 in 0 runs of any group at disk 2, 0 to 3 at disk
  4, and 83, 98 (`writes`) and 72, 83 to 85 (`election`) at disk 8; the median first leader came at t=65.5 (jitter 0)
  and 67 (jitter 1) at disk 8 persisting first, against 27 and 27.5 answering early, and the median final term was 5 to
  7 against 1 or 2. No run answering early left the client unfinished.
- **Controls:** answering early without a crash, all 1 800 cost runs equal their control runs in the eight columns of
  C2 (the `events` column differs by the `sync` firings); the control's 600 rows equal, cell for cell, the `pipeline-1`
  and `pipeline-4` rows of `exp-0026-pipeline`'s run table made with v1.26's build on the same seeds (on the held-out
  seeds the comparison is with the committed table).

## Hypotheses, committed before any held-out run

Counts are runs out of 100 per group (scenario, cluster line, conditions). In H1 and H2, the bounds of none at
`disk=2` and of all 100 at `disk=8` with jitter 0 (H1) are derived above; the others (`disk=4`, jitter 1, and H2 at
`disk=8`) are set below the development counts, not derived.

- **H0 (the rule keeps Raft safe).** In every run with `persist=first` (all of `exp-0042-power`'s 2 400 and
  `exp-0042-cost`'s 1 800): `violations`, `lost_commits`, `split_terms`, `double_votes`, and `halts` are 0. Refuted by one
  such run with any of them above 0.
- **H1 (lost commits without it).** `power-loss-writes`, `persist=later`, lost writes: at `disk=2`, no run has
  `lost_commits` > 0, at jitter 0 or 1 (derived); at `disk=8`, jitter 0, all 100 do (derived); at `disk=4`, jitter 0, at
  least 40 do; at jitter 1, at least 15 at `disk=4` and at least 80 at `disk=8`. Refuted by any group outside its bound.
- **H2 (two leaderships of a term without it).** `power-loss-election`, `persist=later`, lost writes: at `disk=2`, no
  run has `split_terms` > 0, at jitter 0 or 1 (derived); at `disk=4` at least 30 at jitter 0 and at least 5 at jitter 1;
  at `disk=8` at least 80 at jitter 0 and at jitter 1. Refuted by any group outside its bound.
- **H3 (the violations come from lost writes).** In every `exp-0042-power` run: `violations` > 0 exactly when
  `lost_commits` + `split_terms` + `halts` > 0; every run with `violations` > 0, and every run with `halts` > 0, has
  `writes_lost` > 0, and so does every run with `lost_commits` > 0 or `split_terms` > 0; at `disk=4` every run with
  `split_terms` > 0 also has `double_votes` > 0 (at 4 the first leader keeps its own term, so a second leadership needs
  voters that grant twice; at 8 it can lose its term and lead the same term again with no vote granted twice). Refuted
  by one run against any clause.
- **H4 (tearing loses less).** For each scenario, delay, and condition with `persist=later`, the runs with
  `lost_commits` > 0 (`writes`) or `split_terms` > 0 (`election`) with `torn=on` are no more than with lost writes.
  Refuted by one group where torn writes give more.
- **H5 (the cost, per write).** At jitter 0 with `persist=first`, in every run, `client_finish` is later than in the
  control's run of the same scenario and seed by at least `32·disk` for `pipeline-1` (32, 64, 128 at `disk` 1, 2, 4)
  and at least `8·disk` for `pipeline-4`. Exact by derivation for runs whose leader is elected before the client starts
  and whose writes are not retried; on the others the bound rests on the disk only delaying. Refuted by one run below
  its bound, or by a run whose client does not finish by the horizon (every such run finished in development).
- **H6 (the rule's cost to liveness).** In each `exp-0042-power` group with `persist=first`, the client finishes its
  six writes by t=300 in every run at `disk=2`, and fails to in at least 50 of 100 runs at `disk=8`: the first election
  waits for two syncs and is often split, so the first leader comes late, and each write then takes 24 ticks at jitter 0
  instead of 8, beyond the client's 20-tick timeout. Refuted by an unfinished run at `disk=2`, or a group at `disk=8`
  below 50.
- **C1 (control: the feature off reproduces an earlier dataset).** `exp-0042-control`'s run table equals the committed
  `exp-0026-pipeline-runs.csv` rows of `pipeline-1` and `pipeline-4`, cell for cell below the provenance line.
- **C2 (control of the implementation: answering early without a crash is the protocol without the rule plus sync
  timers).** Every `exp-0042-cost` run with `persist=later` equals the control's run of the same scenario, seed, and
  conditions in `sent`, `delivered`, `leader_terms`, `applied`, `violations`, `client_requests`, `client_completed`, and
  `client_finish` (empty in both or equal). Refuted by one difference.

## Method and controls

- Registration: this record and the three plans are committed and pushed before any run on seeds 101-200.
- One `report` per plan with the gate's jar: `java -jar build/chronos.jar report docs/06-experiments/data/PLAN.plan OUT`;
  the tables and charts under `docs/06-experiments/data/`; the analysis reads only the run tables (`*-runs.csv`).
- Controls: C1 (the feature off reproduces an earlier dataset), the `persist=first` arms (the same faults with the rule:
  H0), and C2 (the disk without a crash changes nothing a client sees).
- For the power scenarios the control is the `persist=first` arm, and H3 ties every violation and halt to a lost write;
  C1 controls the pipeline scenarios only.

## Results

Run on 2026-11-10 from a clean worktree at the pre-registration commit `54bb9ce` (pushed before the run), with
Eclipse Temurin `25.0.4.1+1-LTS` on Linux 6.18, source digest `408ebd38…`. 9000 runs; datasets committed as
`e70d6b4` (runs and summaries of [the power plan](data/exp-0042-power-runs.csv), [the cost plan](data/exp-0042-cost-runs.csv),
and [the control](data/exp-0042-control-runs.csv)). C1's comparison was run first and was empty. The hypotheses were
then read with a scratch script that applies each one as written.

| Hypothesis | Verdict | What the data show |
|---|---|---|
| H0 | Supported | 0 runs of the 4 200 persisting first with a violation, a lost commit, a split term, a vote granted twice, or a halt |
| H1 | Supported | Runs with a lost commit, `power-loss-writes` answering early with lost writes: 0 and 0 at `disk=2` (jitter 0, 1); 66 and 21 at `disk=4` (at least 40, 15); 100 and 99 at `disk=8` (all 100, at least 80) |
| H2 | Supported | Runs with a split term, `power-loss-election` answering early with lost writes: 0 and 0 at `disk=2`; 57 and 15 at `disk=4` (at least 30, 5); 99 and 98 at `disk=8` (at least 80 each) |
| H3 | Supported | In all 4 800 power runs a violation came exactly with a lost commit, a split term, or a halt; every run with a violation, a lost commit, or a split term had lost writes; no server halted; every split term at `disk=4` came with a vote granted twice |
| H4 | Supported | Torn writes never gave more runs with a lost commit or split term than lost writes, in any of the 12 groups (at `disk=8`, jitter 0: 16 against 100 lost commits, 22 against 99 split terms) |
| H5 | **Not supported** | 598 of the 600 runs at jitter 0 persisting first were at least `32·disk` (`pipeline-1`) or `8·disk` (`pipeline-4`) later than the control, 468 exactly at the bound and 130 above it; one seed (124) at `disk=4` was 3 ticks under it in both scenarios (125 against 128, 29 against 32). See below |
| H6 | Supported | Persisting first, every client finished by t=300 at `disk=2`; at `disk=8`, 87 and 94 (`writes`, jitter 0 and 1) and 67 and 82 (`election`) of 100 did not with lost writes, 87, 94, 66, and 76 with torn writes (at least 50) |
| C1 | Supported | `exp-0042-control`'s 600 rows equal the committed `exp-0026-pipeline-runs.csv` rows of `pipeline-1` and `pipeline-4`, cell for cell |
| C2 | Supported | All 1 800 cost runs answering early equal the control's run of the same scenario, seed, and conditions in the eight columns |

**Why H5 failed.** The derivation behind the bound counts one sync per write on every server: a write waits for the
leader's sync, its `AppendEntries` for each follower's, two whole syncs, `2·disk` ticks per write. Group commit (D3)
lets a write join a sync already pending. In seed 124 at `disk=4` that happened once on every server: the run made 85
syncs instead of 90 (`pipeline-1`) and 25 instead of 30 (`pipeline-4`), and the client finished 3 ticks under the
bound. Across all 600 runs, these two are the only ones with fewer syncs than one per write per server, and the only
ones under the bound; the 130 above it include all 34 runs with more syncs (a later election, a retry). No development run (seeds
1–100) had fewer syncs, so the record's condition ("exact … for runs whose leader is elected before the client starts
and whose writes are not retried; on the others the bound rests on the disk only delaying") missed this case: the
disk only delays a run against no disk, but a shared sync can make one write cheaper than two whole syncs. So
`2·disk` per write is the rule's usual cost (468 of 600 runs exactly), not a lower bound.

**Reported as found, with no prediction:**
- **The first leader** (median tick, jitter 0 and 1): 26 and 27 answering early at every delay; persisting first, 30
  and 31 at `disk=2`, 34 and 36 at `disk=4`, 46 and 65 at `disk=8`.
- **Lost writes persisting first** (runs of 100 with any): in `power-loss-election` 98 to 100 with lost writes and
  45 to 55 with torn ones, at every delay; in `power-loss-writes` 0 at `disk=2`, 0 or 1 at `disk=4`, and 31 to 57 at
  `disk=8`. None led to a violation (H0).
- **Votes granted twice answering early** (runs of 100): 72 and 35 at `disk=4` and 74 and 71 at `disk=8` in
  `power-loss-election` with lost writes (jitter 0, 1); 0 in `power-loss-writes`.

**What this does not show.** Two power-loss scenarios that cut every server at once, five servers, one placement,
two jitters, no loss; one disk delay per run and the same on every server; no recovery that knows it lost data;
finite seeded runs, not a proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-11-10 | — | Planned; hypotheses committed before the first run |
| 2026-11-10 | `84b1aa4` | Pre-registered: the record with the build audit's wording (`576e1a5`) and the three plans, pushed before any run on seeds 101–200 |
| 2026-11-10 | `54bb9ce` | Run on seeds 101–200 from the pre-registration commit (datasets `e70d6b4`): H0–H4, H6, C1, and C2 supported; H5 not supported (one seed under its bound, by group commit) |
