---
title: "Open questions and constraints"
type: reference
status: open
created: 2026-10-17
updated: 2026-10-23
tags: [chronos]
---

# Open questions and constraints

These questions do not block the v0.1 foundation. Resolve them before affected work.

| Question | Needed before | Default for now |
|---|---|---|
| Does the course allow Java 25 and external test/UI dependencies? | Formal submission / UI | Java 25 headless foundation; no claim of professor approval |
| What AI assistance/disclosure rules apply? | Submission | Record Codex/Claude assistance, require student understanding |
| Is inheritance specifically assessed? | Course rubric mapping | Prefer composition; do not add a fake hierarchy |
| Is the user's requested Opus 5.5 model available? | Launching Claude Code with that model | Verify selector/account; do not invent an alias |
| What license should original project code use? | Public licensing or external reuse | All rights reserved pending owner choice |
| What physical duration should one tick represent? | Network/timer scenarios | Dimensionless integer ticks |
| What RNG and stream partition scheme should be used? | Random latency/loss/elections | **Resolved** by [ADR-0007](../05-decisions/0007-seeded-variability.md): SplitMix64, keyed streams per consumer |
| What is the crash/durability model? | v0.4 recovery | **Resolved** by [ADR-0009](../05-decisions/0009-replication-recovery-partitions.md): the behavior object is disk plus memory; documented durable fields survive, `onRecover` resets the rest; writes are atomic |
| Should Raft add PreVote? | Availability experiments | Answered in v1.1: opt-in PreVote removes the disruptive rejoin (EXP-0013) and leader churn under loss (EXP-0014), at the cost of an extra round trip and more split elections on a three-node side |
| Should a leader step down without a majority (CheckQuorum)? | Availability experiments | Answered in v1.2: opt-in CheckQuorum cut a cut-off leader's lost commands from 8 to 1–3 (EXP-0015). It needs PreVote to avoid a disruptive rejoin, and it costs unnecessary step-downs at 200‰ loss and above (EXP-0016) |
| Would a longer CheckQuorum window, or the lease rule on real votes (§4.2.3), change the trade-off? | Timing plans; membership change | Partly answered in v1.4: more heartbeats per window lower the cost sharply (with PreVote at 300‰: 0.00, 22.83, and 96.47 unavailable ticks at heartbeat 4, 8, and 12; EXP-0019). Answered in v1.6: the window's length does not matter apart from the ratio. Timeouts 40–80 at heartbeat 8 behaved like 20–40 at heartbeat 4, and latency did not change CheckQuorum's step-downs (EXP-0021). The lease rule on real votes was added in v1.10, where removed servers make it matter (next row) |
| Do PreVote's and CheckQuorum's results depend on the cluster? | Timing plans | Answered in v1.4 for heartbeat and size (EXP-0019): PreVote alone lost leaders at heartbeat 12; seven nodes lose more leaders without options; three pay more for CheckQuorum (narrowly). Latency and the timeout range followed in v1.6: results follow the ratios of heartbeat and latency to the timeout, not the tick unit (EXP-0021) |
| Can retried client commands run exactly once? | Client retries | Answered in v1.5: with per-client sessions and a client that reuses its sequence number, no duplicate in 240 runs; a client that uses new numbers ran 149 commands again (EXP-0020). Concurrent requests per client arrived in v1.11, read-only queries in v1.7, and session expiry in v1.12 (EXP-0027) |
| Can a cut-off leader serve stale reads, and does ReadIndex prevent it? | Read-only queries | Answered in v1.7: `LOCAL` reads were stale in 119 of 120 runs without CheckQuorum and loss; ReadIndex had none in 480 runs (EXP-0022). CheckQuorum also prevented them, but only by timing. Follower reads arrived in v1.11, lease reads in v1.13 (next row) |
| How much does a lease save, and how far can a clock drift before lease reads go stale? | Lease reads | Answered in v1.13 (EXP-0028): inside the bound (rates 1000 and 950) no lease read was stale in 600 runs, nor at 500; at 250 in 29, 12, and 4 of 100 runs (jitter 0, 1, loss) and at 100 in 97, 95, and 52. Lease runs sent fewer messages in all 1500 pairs. ReadIndex was never stale. Open: a fast follower's clock, seeded drift on every clock, and a lease counted from the first reply |
| How much does a leadership transfer save, and what does it cost when it fails? | Leadership transfer | Answered in v1.8 (EXP-0023): 4–6 unavailable ticks against a crash's 19–95; a lost target aborts and costs about 10 ticks more than a crash; at 100‰, 13–15% of transfers did not complete. Choosing a target automatically, and the §4.2.3 rule on real votes, are open |
| What does log compaction save when a server recovers far behind, and what does it cost? | Snapshots | Answered in v1.9 (EXP-0024): without loss the leader carried 29–57% of the entries, every log stayed under the threshold, and a threshold not reached before the recovery changed nothing. Open: message sizes (a snapshot here costs what a heartbeat does), chunked transfer, and a follower one reply behind being sent a snapshot it did not need |
| How much does a removed server left running disrupt the cluster, and what stops it? | Membership changes | Answered in v1.10 (EXP-0025): without protection it deposed 4–7 leaders per loss-free run (91–177 unavailable ticks); the vote lease kept one leader in every loss-free run and 91 of 100 at 100‰; PreVote kept every term in all of them |
| What does latency do to adding a server? | Membership changes | Answered in v1.10 (EXP-0025): with a minimum election timeout of 20, an addition committed in exactly 4×latency ticks up to latency 9 and never at 10 or 12; snapshots changed when, not whether. Open: catching a server up before the change starts, and joint consensus. The laboratory control arrived in v1.15: replayed on other seeds, a recorded change applied wherever its recipient led, about one seed in five (EXP-0030) |
| How much sooner does a client finish with several writes in flight, and what does it lose? | Client features | Answered in v1.11 (EXP-0026): eight writes in flight finished 2.9 times sooner than one at jitter 0, but with jitter every run with four or more in flight executed some writes out of order, and under loss one slow write let a session grow to all 16 numbers. Open: FIFO client order as an option (§11.1.2) |
| What does a session timeout keep, and what does it cost a client cut off for longer? | Session expiry | Answered in v1.12 (EXP-0027): without a timeout every session stayed open; at 150 two, at 60 one or two. A client cut off for 100 ticks lost its commands when it stopped, and registering again ran a command twice in 100, 41, and 48 of 100 runs (jitter 0, 1, and loss). A client that kept alive every 20 ticks lost its session in 19 of 100 lossy runs at 60. Open: keep-alives that are retried and an LRU bound. Clocks that drift arrived in v1.13; the log's time never runs backwards, but a slow leader's stamps lag true time |
| What does a read at a follower cost, and how much does it spare the leader? | Client features | Answered in v1.11 (EXP-0026): about 1.7 times the read time, and 42% fewer messages at the busiest server at jitter 0 (28% at jitter 1). Open: a leader that batches its own read-index queries into one probe round, which would narrow the gap (v1.16). Lease-based reads arrived in v1.13 |
| How available is a leader that is never deposed but whose messages are lost? | Availability under loss | Answered in v1.14 (EXP-0029): up to 100‰ `confirmed` equalled `available` in at least 99 of 100 runs per configuration; with PreVote at 300‰ the leader was never deposed but went unconfirmed in 85 of 100 runs, about 10 ticks a run; PreVote still cut unconfirmed ticks to 0.08–0.17 times the plain configuration's. Open: the same measure with client load, where a confirmed leader may still fail to commit |
| Were EXP-0011's non-converged runs settling or diverged? | Time series | Answered in v1.3: settling. Each had an election running at the horizon or a leader for at most 21 ticks (EXP-0018) |
| What event schema enables replay? | Experiment/replay persistence | Lambdas remain in-memory only |

Make each resolved architectural choice an ADR and update affected notes.
[Decision register](../05-decisions/index.md) · [Roadmap](../01-project/roadmap.md)
