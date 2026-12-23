---
title: "EXP-0072 — Do generated schedules find the defects already known? (ADR-0066 P4)"
type: experiment
status: verified
created: 2026-12-23
updated: 2026-12-23
tags: [chronos]
---

# EXP-0072 — Do generated schedules find the defects already known? (ADR-0066 P4)

## Question

If Chronos is told only which kinds of event exist, and tries them on a grid of ticks, does it find CM13-04, CM13-05,
CM13-06 and C1-1 in the model versions that have them?

**Answer: the first sample found three of the four.** It missed C1-1. Three of four later samples found it, once or twice
in about 9,100 runs each. Trying every combination of the three kinds of event it needs found it 56 times.

## Kind of result

**Simulated results.** Nothing here ran ComputeMesh. Coverage says which cases were tried in the model. It is not
correctness, and no share in this record is a reliability figure.

## Method

| Item | Value |
|---|---|
| Code | `bb86b0f`, clean tree |
| Environment | Rust 1.97.0, release build, Linux x86_64 |
| Service | One replica, two workers with one slot each, 400 ticks |
| Events | Every kind the model version accepts: 7 for rc.4 to rc.7, 9 for 1.3.0. Each at most once, at most three together |
| Grid | Every 15 ticks from 10 to 160. Each outage, held disk, partition and failed health check lasts 10 or 50 ticks |
| Commit time | 1 and 10 ticks |
| Sample | 5,000 of 177,992 combinations for rc.4 to rc.7, and of 513,932 for 1.3.0 |
| SQLite sync | `normal`, ComputeMesh's default, and `full` |
| Model of 1.3.0 | `computemesh-1.3.0+m2` |

- **The grid and the kinds were chosen before the first run**, and one grid serves all versions. They are not free of
  what I knew: the two commit times are there because a slow commit makes the moments of CM13-04 and CM13-05 longer.
- **The `full` spaces, the extra samples and `three-kinds` came after the first result**, to find out why C1-1 was missed.
- **A defect counts as found** when a schedule fails in the version that has it and the same schedule passes in the
  version that fixed it. C1-1 has no fixed version, so it is the failures of `s1-replicas-stay-up`.
- **Data** is in `docs/06-experiments/data/exp-0072/`: the 14 space files, each one's coverage and cells tables,
  `known-defects.csv`, and the SHA-256 of the larger tables, which `explore` writes again.

```sh
rust/target/release/chronos explore docs/06-experiments/data/exp-0072/spaces/three-kinds.json build/x
```

## Observations

**The defects already known**, in schedules of about 9,300 runs per space:

| Defect | First sample (`normal`) | Same sample (`full`) |
|---|---|---|
| CM13-04, in rc.4 | 259, of which 227 restart the coordinator | 436, of which 404 |
| CM13-05, in rc.5 | 42 | 104 |
| CM13-06, in rc.6 | 1,501 | 1,952 |
| C1-1, in 1.3.0 | **0** | **0**; other samples 1, 2 and 1; `three-kinds` 56 of 5,304 |

- **The 32 without a coordinator restart are not CM13-04.** rc.4 is judged by a stricter rule than rc.5, so the pair of
  versions also differs in what it allows.
- **Why C1-1 is rare.** It needs three given events in one order, with the disk held for longer than two waits of 5 s.
  A sample of 1 in 100 combinations is a poor way to find that. Fewer kinds of event, all combined, is a better one.

**Other failures were looked at too.** No new ComputeMesh defect was found.

| Failure in 1.3.0 | Runs | What it is |
|---|---|---|
| `s3c`, `i4`, `h3` after a power loss, `normal` only | most of the 1,675 | Known: with `sync=normal` a power loss takes the last commits, the epoch included. `--sync full` avoids it |
| `s3c-restart-bound`, `full` | 304 in four samples | The question already open with ComputeMesh's maintainer, but wider: see below |
| `s5-health-kills`, `full` | 33 in four samples | **An error in Chronos's check.** See below |

- **`restarts` after a failed start.** The open question was about a failed start the coordinator never heard of. That is
  32 of the 304. In the other 272 it did hear of it, and was restarted before saving that. In both, the stored state still
  says the replica runs, so one restart is counted for a start that never happened.
- **`s5` misjudges a replica that ends in the tick it starts.** It expects the first health report, and leaves out reports
  from the last tick, which here is the same one. All 33 are of this kind. The name `computemesh-1.3.0+m2` keeps the
  error, because a name's rules do not change. **Corrected afterwards** as `computemesh-1.3.0+m3`
  ([ADR-0068](../05-decisions/0068-s5-counts-the-first-report.md)): the same four samples then lose these 33 failures and
  nothing else.

**What the coverage table shows.** In `three-kinds`, a coordinator crash struck seven different states. All 56
failures are the 56 crashes that struck a service already recorded as finished while its stop was not saved. In the
1.3.0 samples `i11-no-late-candidates` and `h2-published-matches-record` examined nothing: a service publishes no output.

**Nothing older changed.** 1,074 commands on the committed files give the same bytes as before.

## What this does not show

- That 1.3.0 has no other defect. A sample of 1 in 100, one replica and one order of events in the same tick were tried.
- That a tool without my knowledge would do as well. I knew the four answers when I chose the kinds and the grid.
