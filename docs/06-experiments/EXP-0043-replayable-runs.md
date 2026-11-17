---
title: "EXP-0043 — Replayable runs: does a run replay from its file alone, and does the schema need the order of its calls?"
type: experiment
status: verified
created: 2026-11-10
updated: 2026-11-17
tags: [chronos]
---

# EXP-0043 — Replayable runs: does a run replay from its file alone, and does the schema need the order of its calls?

## Question

[ADR-0039](../05-decisions/0039-replayable-runs-from-files.md) writes a run as a file of data: how the cluster was built,
every call its driver made on the network (runs to a tick and the controls given between them), and the trace's SHA-256.
A replay builds the cluster again and makes the same calls, with no scenario code. Three questions:
1. **Does every run replay from its file?** For every run behind every committed dataset, does its file, read back and
   replayed, give the recorded trace byte for byte and the same metrics, and in another JVM too?
2. **Is a changed file refused?**
3. **Does the schema need the order of the calls,** which says when each control was given, or would the trace's own
   fault and input lines, replayed at their ticks, do?

## Scenarios

Every plan committed under [data](data/) at the registered revision, as committed: 47 at ADR-0039's base (98 730 runs),
covering every demo family the catalog has (with PreVote, CheckQuorum, the vote lease, read batching, the anchor, disks,
and the other options those plans use), lab scripts, clusters of other sizes, timings, latencies, regions, drift, and
bandwidths:
- **34 plans pre-registered on seeds 101-200** (91 200 runs): `exp-0023-base`, `exp-0023-checkquorum`, `exp-0024`,
  `exp-0025-addition`, `exp-0025-removal`, `exp-0026-pipeline`, `exp-0026-readers`, `exp-0027`, `exp-0028`, `exp-0029`,
  `exp-0030`, `exp-0031-readers`, `exp-0032-pipeline`, `exp-0033-drift`, `exp-0033-followers`, `exp-0034-bound`,
  `exp-0034-retries`, `exp-0035-dense`, `exp-0035-load`, `exp-0036-ahead`, `exp-0036-replace`, `exp-0037-base`,
  `exp-0037-checkquorum`, `exp-0037-down`, `exp-0037-leasevote`, `exp-0038-anchor`, `exp-0038-sizes`,
  `exp-0039-control`, `exp-0039-regions`, `exp-0040-read-back`, `exp-0041`, `exp-0042-control`, `exp-0042-cost`,
  `exp-0042-power`. These runs are the held-out evidence.
- **13 plans run with the seeds they were committed with** (seeds 1-20 to 1-50; 7 530 runs): `exp-0002`, `exp-0011`,
  `exp-0013` to `exp-0020`, `exp-0021-long`, `exp-0021-short`, `exp-0022`. Their committed run tables are why they keep
  their seeds (C1); these runs are **not held out**: the development run below replayed them already, and the
  registered run reproduces that on the gate build.

**This experiment runs only after every experiment registered before it has run.** It executes every plan's held-out
runs and writes their run tables, which would show a pending experiment's results before its own run. At the time of
writing EXP-0038 to EXP-0042 have all run on the work branch and committed their run tables (EXP-0042's at `e70d6b4`).
Each loop below also guards this mechanically: it skips a plan on seeds 101-200 whose own run table is not committed, and
prints `WAITING NAME`.

## Mechanisms, derived before the hypotheses

- **Replay.** The scheduler runs events by tick and insertion order (ADR-0001); callbacks are deterministic, and draws
  come from streams keyed by the seed (ADR-0007). So two networks built the same way and given the same calls in the
  same order insert the same events in the same order, and record the same trace. The file holds how the cluster was
  built and every call, and two runs in a row are one run (ADR-0039 items 1-3).
- **The order of the calls.** A control given at tick g (the latest run's tick) for tick d runs, at d, after the events
  of d queued before it and before those queued after it; replayed at d after a run to d, it runs after all of them. A
  callback never queues an event at its own tick, so every event of d is queued by the end of tick d − 1, but not
  necessarily before the control: the controls still to run at g when it was given (those for g in the same gap of calls,
  or in a later gap while the clock read g; before any run, the nodes' starts) can queue events for g + 1 behind it. So
  the replay at the controls' own ticks equals the run when no control is given two or more ticks ahead and none one tick
  ahead beside a control for its given tick (none for t=1 before any run). A control the run never executed (given
  after its last run, or for a tick past its end) has no line in the trace and is left out of that replay; no
  development run of a committed plan has one. `given_ahead` counts the controls that break this; a run with `given_ahead` 0 replays the same at their ticks by this argument, two controls for one tick included.
  Where `given_ahead` is above 0 the two differ when an event of the control's tick was queued after it and its effect
  changes what that event does: a delivery sent within the last latency ticks, a timer started after the given tick.
- **Corruption.** The file's last line is the SHA-256 of every byte before it, checked before anything is read; a byte
  changed anywhere changes the text the digest covers (a `\r` before a line break removes the byte before it; an invalid
  UTF-8 byte reads as U+FFFD).
- **Across JVMs.** A file holds no time, host, path, or identity hash; the writer iterates lists and sorted maps, and
  formats numbers without the default locale (a file's name too, with `Locale.ROOT`).

## Development runs

(Seeds 1-100 for the 34 plans committed with 101-200, the rest as committed, 98 730 runs, at the builder's revision
`01285c8`; not part of the result.) Every run matched and every metric was equal (98 730 of 98 730); every lab run's
derived script replayed to its trace (16 850 of 16 850); every one of 789 840 one-byte corruptions was refused; every
replayed run table equalled the base build's (`576e1a5`) for the same plan and seeds (47 of 47), and for the 13 plans run
as committed, the committed table (13 of 13). Recorded twice in two JVMs, the second with another default locale and time
zone, every file was identical (98 730), and every one matched when replayed in a third (98 730 of 98 730). Of the 209
pairs of a plan and a scenario, 114 gave a control ahead in every run and 95 in none (no pair mixed): none of the 42 830
runs of the 95 differed at the controls' ticks (455 of them, the `client` demo's, give a crash one tick ahead with no
control for its given tick beside it); 50 668 of the 55 900 runs of the 114 did (90.6 %), at least 20 in every pair (the
fewest: `partition-majority-leader-prevote` in EXP-0013's plan, 20 of 40; in share, `power-loss-writes` in EXP-0042's
plan, 48 of 2 400, whose recovery falls on a tick every server spends down). 1 558 runs give a control one tick ahead
beside one for its given tick; each of them also gives one two ticks ahead. The 1 147 group summaries alone give the
same counts (every group at most 100 runs). A full file averaged 204 KB (108 bytes a trace line), a digest file 1.3 KB.
The planner's prototype and the plan auditor's re-derivation gave the same numbers.

## Hypotheses, committed before any held-out run

- **H1 (replay from data):** in every row of every `NAME-replay.csv`, `match` and `metrics_equal` are 1 (in the committed
  summaries: every `match_min` and `metrics_equal_min` is 1): every run's file, read back and replayed from its data,
  gives the recorded trace (SHA-256 of every line), the recorded end, events, and draws by domain, and the same value of
  every metric. Counterexample: one run whose replay differs in one byte of its trace, a count, or one metric, stops, or
  whose file cannot be written or read.
- **H2 (the laboratory's replay):** every run of a lab script has `lab_match` 1: the script the laboratory derives from
  the file replays to the recorded trace. Counterexample: one lab run that does not.
- **H3 (a changed byte is refused):** every run has `refused` 8: each of eight one-byte changes of each file is refused
  before anything runs. Counterexample: one changed file read without a refusal.
- **H4 (across JVMs):** for every plan, `record PLAN DIR trace=digest` run twice, in two JVMs with different default
  locales and time zones, writes identical files, and `replay DIR` in a third JVM matches every file (status 0).
  Counterexample: one byte that differs, or one file that does not match.
- **C1 (the committed datasets, a control):** for every plan with a committed run table, `NAME-replayed-runs.csv` equals
  it below the provenance line: the runs replayed from files give the committed rows.
- **C2 (the order of the calls, a control):** (a) every run with `given_ahead` 0 has `naive_match` 1 (in the committed
  summaries: every `none_and_differs_max` is 0); (b) of the runs with `given_ahead` above 0, at least 80 % have
  `naive_match` 0 (summed over every group of every summary: the runs that differ, `ahead_and_differs_mean × runs`,
  over the runs ahead, `ahead_mean × runs`; exact, since a mean has two decimals and a group at most 100 runs), and in
  every plan, every scenario with such runs (`ahead_max` 1 in one of its groups) has at least one
  (`ahead_and_differs_max` 1 in one of its groups). Counterexample to (a): one run without a control given ahead that
  differs at their ticks; to (b): fewer than 80 %, or a plan's scenario whose runs give controls ahead and never differ.

## Method and controls

- **Procedure:** three loops, from a clean worktree at the registered revision, after `java tools/Chronos.java build`.
  Each skips, and prints `WAITING NAME` for, a plan on seeds 101-200 whose own run table is not committed:

```sh
waiting() { n=$(basename "$1" .plan); grep -q '^seeds 101-200$' "$1" && [ ! -f "docs/06-experiments/data/$n-runs.csv" ]; }
# H1-H3, C1, C2: every run of every plan, written, read back, replayed, replayed at the controls' ticks, corrupted.
for p in docs/06-experiments/data/*.plan; do n=$(basename "$p" .plan)
  if waiting "$p"; then echo "WAITING $n"; continue; fi
  java -jar build/chronos.jar replay-check "$p" OUT/check || echo "FAILED $p"
done
# C1: the replayed run tables against the committed ones, below the provenance line.
for p in docs/06-experiments/data/*.plan; do n=$(basename "$p" .plan)
  if waiting "$p"; then echo "WAITING $n"; continue; fi
  [ -f "docs/06-experiments/data/$n-runs.csv" ] && { cmp -s <(tail -n +2 "OUT/check/$n-replayed-runs.csv") \
      <(tail -n +2 "docs/06-experiments/data/$n-runs.csv") && echo "SAME $n" || echo "DIFFERENT $n"; }
done
# H4: recorded twice in two JVMs with different default locales and time zones, compared byte for byte, replayed in a
# third.
for p in docs/06-experiments/data/*.plan; do n=$(basename "$p" .plan)
  if waiting "$p"; then echo "WAITING $n"; continue; fi
  java -jar build/chronos.jar record "$p" OUT/a/$n trace=digest
  java -Duser.language=ar -Duser.country=EG -Duser.timezone=Pacific/Kiritimati -jar build/chronos.jar \
      record "$p" OUT/b/$n trace=digest
  diff -rq OUT/a/$n OUT/b/$n > /dev/null && echo "IDENTICAL $n" || echo "DIFFERENT $n"
  java -jar build/chronos.jar replay OUT/a/$n > OUT/replay-$n.txt; echo "status $? $n"; tail -1 OUT/replay-$n.txt
done
```

  One row per run of every plan in `NAME-replay.csv` with the run's identity (scenario, cluster cells, seed, jitter,
  loss, drift) and the measures `end_tick, controls, given_ahead, trace_lines, file_bytes, digest_bytes, match,
  metrics_equal, naive_match, lab_match, corrupted, refused, ahead, ahead_and_differs, none_and_differs`; their summary
  per group in `NAME-replay-summary.csv`.
- **What a row measures:** the run is executed as `experiment` executes it (a lab script through a laboratory session);
  its file is written with its trace and read back from the text; the replay from the file's data is compared with the
  recorded trace and counts (`match`) and its metrics with the executed run's (`metrics_equal`, every metric); the same
  file is replayed with every control given at its own tick after a run there, in tick order (`naive_match`), and
  `given_ahead` counts the controls given two or more ticks before their tick, or one tick before beside a control for
  the tick they were given at (the mechanism above); `ahead` is 1 when `given_ahead` is above 0, `ahead_and_differs`
  when it is and `naive_match` is 0, `none_and_differs` when it is not and `naive_match` is 0, so that a group's summary
  counts both sides of C2; for a lab script, the laboratory's derived script is replayed (`lab_match`); the file is
  corrupted eight times, one byte each, at seeded positions with seeded printable replacements or a line break
  (`corrupted`, `refused`). The file's size with and without the trace (`file_bytes`, `digest_bytes`) is descriptive.
- **Committed with the result:** each plan's `NAME-replay-summary.csv` under `data/exp-0043/`, and the three loops'
  printed lines as `exp-0043-loops.txt`. The per-run tables and the run files are regenerated at the revision, not
  committed; the replayed run tables equal the committed ones (C1) and are not committed again.
- **Controls:** C1 (the replayed runs give the committed tables) and C2 (the same comparison with one part of the
  schema dropped, the order of the calls, finds the differences the mechanism predicts).
- **The run:** these hypotheses are committed and pushed before any held-out run; the summaries are committed
  separately, with the provenance line naming the revision.

## Results

Run on 2026-11-16 from a clean worktree at the pre-registration commit `e5eea6e` (pushed before the run), with
Eclipse Temurin `25.0.4.1+1-LTS` on Linux 6.18, source digest `55ab8637…`, jar SHA-256 `436e0c70…`. 98 730 runs
of the 47 plans (91 200 on seeds 101–200 and 7 530 with their committed seeds); datasets committed as `cfb3512` (each plan's
[summary](data/exp-0043/) and [the loops' printed lines](data/exp-0043/exp-0043-loops.txt)). No loop printed `WAITING`
or `FAILED`, and every replayed plan has as many rows as its committed run table.

**Two container restarts.** The container restarted twice during loop 1. The first attempt was discarded whole: the
second began from a new worktree and an empty output directory. The third ran the same loops in a resumable form
(scratch, not in the repository). It kept the 46 plans whose `replay-check` had finished in the second attempt, with
the same worktree and jar, and ran `exp-0042-power`'s `replay-check` and loops 2 and 3 in full. The loops file shows
all three attempts. The kept plans ran on kernel build `6.18.44-fc-v470`; the rest on `-fc-v509`.

The hypotheses were read with a scratch script that applies each one as written to the per-run tables (regenerated at
the revision, not committed) and the loops' lines; C2 was also counted from the committed summaries, with the same
result.

| Hypothesis | Verdict | What the data show |
|---|---|---|
| H1 | Supported | 98 730 of 98 730 runs with `match` and `metrics_equal` 1; every summary's `match_min` and `metrics_equal_min` is 1 |
| H2 | Supported | 16 850 of 16 850 runs of lab scripts with `lab_match` 1 |
| H3 | Supported | Every run `refused` 8 of its 8 corrupted files: 789 840 of 789 840 refused |
| H4 | Supported | 47 of 47 plans `IDENTICAL`, recorded in two JVMs (the second in `ar-EG` and `Pacific/Kiritimati`); `replay` in a third JVM exited 0 for all 47, every file matching |
| C1 | Supported | 47 of 47 replayed run tables equal the committed ones below the provenance line (`SAME`) |
| C2 | Supported | (a) 0 of the 42 830 runs without a control given ahead differ at the controls' ticks (every `none_and_differs_max` 0); (b) 50 690 of the 55 900 runs with one do (90.7 %; the summaries give the same counts), and each of the 114 pairs of a plan and a scenario with such runs has at least one |

**Reported as found, with no prediction:**
- **The split of the runs** is the development run's: of the 209 pairs of a plan and a scenario, 114 gave a control
  ahead in every run and 95 in none; no pair mixed.
- **The fewest runs that differ** in a pair: `partition-majority-leader-prevote` in EXP-0013's plan, 20 of 40. These
  are the development run's runs, since the 13 plans keep their seeds.
- **The lowest share:** `power-loss-writes` in EXP-0042's plan, 42 of 2 400 (48 in development), then
  `power-loss-election`, 144 of 2 400.
- **Over all runs:** 50 690 of 55 900 differ, against 50 668 in development (90.6 %).
- **Sizes:** a full file averaged 204 KB (at most 1.0 MB) and a digest file 1.3 KB (at most 2 983 bytes). The runs
  gave 1 850 774 controls in all.

**What this does not show.**
- **The same build only.** A file replays on the build that wrote it; nothing here replays across builds.
- **The committed plans' runs only.** These are the plans' scenarios and options, not every possible run (the build
  audit's random harness covered others on development seeds).
- **The trace, not the state.** A replay compares the trace and the file's counts, not the nodes' state beyond what
  the trace shows.
- **Accidental changes only.** The corruptions are one byte at seeded positions. A file edited and resealed with a
  new SHA-256 is read if it keeps the written form: the digest is not a signature.
- **One environment.** One JVM vendor and version, and one operating system.
- **Evidence, not proof.** These are finite seeded runs.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-11-10 | — | Planned; hypotheses committed before the first run |
| 2026-11-16 | `f0cf87c` | Pre-registered: the record with the build audit's fixes (`afacea9`, `c83ec08`, `233de41`) and wording (`32e9932`), pushed before any run on seeds 101–200, after EXP-0038 to EXP-0042 have all run |
| 2026-11-16 | `e5eea6e` | Run on every committed plan from the pre-registration commit, resumed after two container restarts (datasets `cfb3512`): H1–H4, C1, and C2 supported |
