---
title: "Experiment register"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-22
tags: [chronos]
---

# Experiment register

Experiments need a question, hypothesis, reproducible method, result, and limitations.
Do not fill result fields from expectations. Use the [methodology](methodology.md)
and [template](../90-templates/experiment-template.md).

| ID | Question | State |
|---|---|---|
| [EXP-0001](EXP-0001-scheduler-determinism.md) | Does the foundation reproduce a fixed ordered trace? | See record |
| [EXP-0002](EXP-0002-majority-partition.md) | Can a minority commit after a partition? | Verified at `beb036f`: no minority commit in 80 runs; re-run through the runner at `1c19591` with the same counts ([data](data/exp-0002-summary.csv)) |
| [EXP-0003](EXP-0003-jdk-only-foundation.md) | Can the entire foundation build and verify with the JDK alone? | Verified in hosted CI at `a1120e1` |
| [EXP-0004](EXP-0004-foundation-audit-mutation-probe.md) | Do the tests detect injected scheduler/time defects? | Verified on Java 25 at `6c17477` |
| [EXP-0005](EXP-0005-five-node-flood-trace.md) | Does the five-node trace match a hand prediction, every run? | Verified at `c92e786` |
| [EXP-0006](EXP-0006-network-mutation-probe.md) | Do the tests detect injected network defects? | Verified at `c92e786` (25/25) |
| [EXP-0007](EXP-0007-seeded-variability.md) | Are seeded jitter/loss rules exact, reproducible, and well tested? | Verified at `f36afa4` |
| [EXP-0008](EXP-0008-raft-elections.md) | Do Raft elections keep their invariants and re-elect after a crash? | Verified at `757d184` |
| [EXP-0009](EXP-0009-raft-replication.md) | Do replication and recovery keep the log invariants, and do the tests catch defects? | Verified at `6e9483a` (127/127) |
| [EXP-0010](EXP-0010-laboratory.md) | Does the laboratory replay exactly, stay separate from the simulation, and work on a real display? | Verified at `d3f9e41` (Xvfb walkthrough, parity, probe) |
| [EXP-0011](EXP-0011-loss-and-elections.md) | How does message loss change Raft elections? | Verified at `1c19591`: 150 runs, no violations; loss delays the first leader and deposes working leaders ([data](data/exp-0011-summary.csv)) |
| [EXP-0012](EXP-0012-experiment-runner.md) | Can the experiment runner's results be trusted (consistency, reproducibility, provenance, boundaries, test strength)? | Verified at `3a7d8c8`: 71/71 applicable mutants killed; datasets byte for byte; 11/11 injections rejected |
| [EXP-0013](EXP-0013-prevote-partition.md) | Does PreVote remove the disruptive rejoin without changing safety? | Verified at `3053ad2`: 160 runs, no violations; one leader in 40/40 majority-leader PreVote runs (0/40 without); leaderless three-node side 7/40 against 4/40 ([data](data/exp-0013-summary.csv)) |
| [EXP-0014](EXP-0014-prevote-loss.md) | Does PreVote stop leader churn under message loss, and what does it cost? | Verified at `3053ad2`: 300 runs; with PreVote no leader was deposed at any loss level (1.00 leader terms against 3.93 at 300 per mille); first leader +4 ticks without loss ([data](data/exp-0014-summary.csv)) |
| [EXP-0015](EXP-0015-checkquorum-stale-leader.md) | With CheckQuorum, does a cut-off leader stop silently losing commands, and what does stepping down cost with and without PreVote? | Verified at `1b2c29b`: 240 runs, no violations; lost commands fell from 8 to 1–3; CheckQuorum alone caused a disruptive rejoin (2.70 leader terms against 2.00), PreVote with it did not, except in one pair (a spurious step-down) ([data](data/exp-0015-summary.csv)) |
| [EXP-0016](EXP-0016-checkquorum-loss.md) | How often does message loss make a working leader step down under CheckQuorum? | Verified at `1b2c29b`: 600 runs, no violations; no step-down at 0–100‰; with PreVote, 12/30 runs at 300‰ had a leader give way (1.40 leader terms against 1.00) ([data](data/exp-0016-summary.csv)) |
| [EXP-0017](EXP-0017-stale-leader-time.md) | How long does a stale leader last, with and without PreVote and CheckQuorum? (time series) | Verified at `cdf713f`: 160 runs; stale leader 90–99 ticks without CheckQuorum, about 30 with it; with PreVote no extra unavailable tick ([data](data/exp-0017-timeline.csv)) |
| [EXP-0018](EXP-0018-availability-under-loss.md) | How long is a lossy cluster without a leader that can commit, and were non-converged runs settling? (time series) | Verified at `cdf713f`: 600 runs; with PreVote an available leader at every tick after the first, at every loss level (57.80 unavailable ticks without it at 300 per mille); EXP-0011's non-converged runs were settling ([data](data/exp-0018-timeline.csv)) |
| [EXP-0019](EXP-0019-timing-and-size.md) | How do PreVote's and CheckQuorum's results under loss depend on the heartbeat and the cluster size? | Verified at `d6b2c20`: 1800 runs, no violations; H0–H6 supported (H6 narrowly); PreVote alone lost a leader in 4/30 runs at heartbeat 12; with PreVote, CheckQuorum cost 0.00, 22.83, and 96.47 unavailable ticks at heartbeat 4, 8, and 12 at 300 per mille ([data](data/exp-0019-timeline-summary.csv)) |
| [EXP-0020](EXP-0020-client-retries.md) | Do per-client sessions make retried commands run exactly once, also under loss, and what do they cost? | Verified at `e0cc076`: 480 runs, no violations; exactly-once 0 duplicates in 240 runs, at-least-once 149 extra executions, with identical traffic; H3 and H4 not supported (the designed crash did not happen in many lossy runs) ([data](data/exp-0020-summary.csv)) |
| [EXP-0021](EXP-0021-window-and-ratios.md) | Does a result under loss depend on the window's length in ticks, or only on the ratios of heartbeat and latency to it? | Verified at `1f42719`: 2000 runs in two plans, no violations; H0–H5 supported. Doubling every length changed no mean beyond its tolerance; latency 4 delayed the first leader by 7–23 ticks without changing CheckQuorum's step-downs; a 40-tick window at heartbeat 8 behaved like EXP-0019's heartbeat 4 ([data](data/exp-0021-long-summary.csv)) |
| [EXP-0022](EXP-0022-stale-reads.md) | Does ReadIndex remove the stale reads a cut-off leader serves, what does it cost, and how do PreVote and CheckQuorum change that? | Verified at `1b2fb68`: 960 runs, no violations; no stale `READ_INDEX` read; `LOCAL` without CheckQuorum stale in 119 of 120 runs without loss (H2 not supported: one split election hit the deadline); with CheckQuorum none stale, by a timing margin ([data](data/exp-0022-summary.csv)) |
| [EXP-0023](EXP-0023-leadership-transfer.md) | How much unavailability does a leadership transfer save against crashing the leader, how often does loss stop one, and what does a lost target cost? | Verified at `42d39ed`: 3600 runs in two plans, no violations; every loss-free transfer completed and was unavailable for 4–6 ticks against a crash's 19–95 in all 800 pairs; every loss-free lost target aborted; 13–15 of 100 transfers per arm did not complete at 100‰ ([data](data/exp-0023-base-summary.csv), [data](data/exp-0023-checkquorum-summary.csv)) |
| [EXP-0024](EXP-0024-snapshots-catch-up.md) | What does log compaction change when a server recovers far behind: how short the logs stay, how many entries the leader stops sending, and when it must send a snapshot? | Verified at `47dc664`: 1500 runs, no violations; without loss all converged and every log stayed under the threshold; compaction cut the entries carried to 29–57%; a threshold of 32 changed nothing on the wire at jitter 0; at jitter 1 followers one reply behind were sometimes sent snapshots ([data](data/exp-0024-summary.csv)) |
| [EXP-0025](EXP-0025-membership-changes.md) | How much does a removed server left running disrupt the cluster, and what do the vote lease and PreVote change? What does link latency, against the minimum election timeout, do to adding a server, with and without snapshots? | Verified at `83e410c`: 3200 runs, no violations; without protection a removed server deposed 4–7 leaders per run; the vote lease kept one leader in every loss-free run and PreVote also kept every term; additions committed in exactly 4×latency ticks up to latency 9 and never at 10 or 12 (minimum timeout 20); snapshots did not change which committed ([removal](data/exp-0025-removal-summary.csv), [addition](data/exp-0025-addition-summary.csv)) |
| [EXP-0026](EXP-0026-pipelining-and-follower-reads.md) | How much sooner does a client finish with several writes in flight, how often do they execute out of order, and do floors keep sessions small? What does a read at a follower cost against one at the leader, and how much does it spare the leader? | Verified at `314b110`: 1800 runs, no violations, duplicates, or stale reads; a window of 8 finished 2.9 times sooner than 1 at jitter 0, but with jitter every run with 4 or more in flight reordered writes; follower reads took about 1.7 times as long and spared the busiest server 42% of its messages at jitter 0 and 28% at jitter 1 ([pipeline](data/exp-0026-pipeline-summary.csv), [readers](data/exp-0026-readers-summary.csv)) |

Build duration is not a simulation benchmark. Deterministic repeatability is not
Raft correctness, real distributed performance, or a production reliability claim.
