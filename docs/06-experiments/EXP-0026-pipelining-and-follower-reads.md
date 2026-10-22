---
title: "EXP-0026 — Several writes in flight, and reads at followers"
type: experiment
status: planned
created: 2026-10-22
updated: 2026-10-22
tags: [chronos]
---

# EXP-0026 — Several writes in flight, and reads at followers

## Question and hypothesis

Two questions about the client features of
[ADR-0022](../05-decisions/0022-client-features.md) (Ongaro 2014, §6.3, §6.4,
and §11.1.2):
1. **A window of writes in flight** (§6.3). How much sooner does a client
   finish with 2, 4, or 8 writes outstanding instead of 1? How often do its
   writes execute out of the order it issued them, which Raft does not prevent
   (§11.1.2)? Does the acknowledged floor keep each session to about a window
   of numbers?
2. **Reads at followers** (§6.4). What does a read cost at a follower that
   asks the leader for a read index, against a read at the leader? How much
   does it spare the leader?

The dissertation describes both and gives no numbers for settings like these.

### Part 1: a window of writes

**Scenario:** the `pipeline` demo with windows `W` = 1, 2, 4, and 8.
- Five servers, latency 2, the demos' timing (election timeout 20–40,
  heartbeat 8). The run ends at t=400.
- An exactly-once client on n6 writes `x=1` … `x=16` from t=40 with `W`
  writes outstanding and a retry timeout of 20. Its first guess at the leader
  is n1.

**Mechanisms at jitter 0, derived from the rules before registration:**
- **One round per window.** A write sent at `t` reaches the leader at `t+2`.
  The leader appends it and sends it on at once; the replies at `t+6` commit
  it, and the success reaches the client at `t+8`. The `W` writes of a window
  travel together, so 16 writes take 16/`W` rounds:
  **`client_finish` = 40 + 128/`W`** (168, 104, 72, 56).
- **One more round trip when n1 does not lead.** n1 refuses the first window
  with a hint, and the client sends it again to the leader: 4 more ticks,
  once. The servers elect the same leader for every window of a seed, since
  the client sends nothing before t=40.
- These hold when the first leader is elected before t=40, so that n1 knows it
  when the first window arrives at t=42, and keeps leading: without jitter or
  loss nothing deposes it.
- **Nothing is reordered:** the writes of a window are delivered in one tick,
  in the order sent, and the leader appends them in that order.
- **Sessions:** with `W` ≥ 2, each write of the last window carries the floor
  17−`W`, so each session ends with the `W` numbers 17−`W` … 16. A window of 1
  sends no floor, and each session keeps all 16.

**Whatever the network:**
- **A window of 1 never reorders.** The client sends write `k+1` only after
  the success for write `k`, which the leader sends only after applying it.
- **With jitter**, each delivery takes 0–2 extra ticks. Writes sent in one
  tick can then overtake each other, and more writes in flight give more
  chances. So reordering should grow with `W`.
- **A window cannot hurt without loss**: a wider window starts each write no
  later. With loss, a write lost late in a wide window can still hold up the
  finish (ADR-0022, item 5).

### Part 2: reads at followers

**Scenario:** the `readers` demo in `read-index` and `follower` modes.
- Five servers, the same timing; the run ends at t=300.
- A writer on n6 writes `x=1` … `x=4` from t=40, one at a time.
- Three readers on n7–n9 each read `x` twelve times from t=45, four reads
  outstanding. Each reader has a retry timeout of 40.
- In `read-index` mode every read goes to the leader, first guessed as n1. In
  `follower` mode reader `i` reads at its home `n(i+1)`: n2, n3, and n4.

**Mechanisms at jitter 0, derived from the rules before registration:**
- **At the leader, a read takes four latencies, 8 ticks:** the query, a probe
  round confirming the leader (out and back), and the answer. When n1 does not
  lead, it refuses each reader's first four reads with a hint, adding 4 ticks
  to 12 reads. So **`read_ticks` = 288 when n1 leads, 336 otherwise.**
- **At a follower,** the first query of a quiet follower takes six latencies,
  12 ticks: the query, the follower's read-index request and the leader's
  probe round, the reply, and the answer. A follower keeps one request
  outstanding, so queries that arrive meanwhile wait for the next request.
  - Followed tick by tick, a reader's twelve reads take 12, then 20 three
    times, then 16 eight times: 200 ticks in all, over six requests.
  - A reader whose home leads reads at the leader instead: 12 × 8 = 96.
- **So in `follower` mode, `read_ticks` = 600 when n1 or n5 leads (no home
  leads), and 496 = 2 × 200 + 96 when n2, n3, or n4 leads.** The pair
  (288, 496) is impossible: when n1 leads, no reader's home does.
- These hold under the same condition as in part 1: the first leader is
  elected before t=40 and keeps leading.
- **Load.** In `read-index` mode the leader answers 36 queries and runs a probe
  round for each. In `follower` mode it handles 18 read-index requests (when no
  home leads), each with its round, and the followers answer the queries. So
  the busiest server should handle fewer messages.
- **With jitter 1,** a follower read waits at most ten latencies of 3 ticks
  each, 30 ticks, so the timeout of 40 sends no retry without loss.

### Hypotheses, committed before any run

- **H0 (safety):** in all 1800 runs, `violations` = 0 and
  `client_duplicates` = 0; in all 600 reader runs, `stale_reads` = 0.
- **H1 (a window at jitter 0):** at least 90 of the 100 seeds have
  `first_leader_tick` < 40 and `leader_terms` = 1 in all four windows. In each
  of those seeds:
  - `client_finish` = 40 + 128/`W` + `d` for every window, with `d` = 0 or 4
    and the same `d` for all four windows;
  - `reordered_writes` = 0;
  - `session_size` = `W` for `W` ≥ 2, and 16 for `W` = 1.
- **H2 (one at a time is never reordered):** `reordered_writes` = 0 in all 300
  runs with `W` = 1.
- **H3 (reordering grows with the window):** at jitter 2 without loss,
  `reordered_writes` > 0 in at least 40 of 100 runs at `W` = 2, at least 85
  at `W` = 4, and at least 95 at `W` = 8. Its mean rises strictly from
  `W` = 1 to 2, 4, and 8.
- **H4 (a wider window finishes sooner without loss):** in all 200 loss-free
  seed–condition pairs, `client_finish` strictly falls from `W` = 1 to 2, from
  2 to 4, and from 4 to 8 (600 comparisons).
- **H5 (reads at jitter 0):** at least 90 of the 100 seeds have
  `first_leader_tick` < 40 and `leader_terms` = 1 in both modes. In each of
  those seeds, `read_ticks` is 288 or 336 in `read-index` mode and 496 or 600
  in `follower` mode, and the pair is never (288, 496). In all 400 loss-free
  runs, both modes answer all 36 reads (`client_reads` = 36).
- **H6 (follower reads trade latency for load):**
  - in all 200 loss-free pairs, `read_ticks` is higher in `follower` mode;
  - at jitter 0, `busiest_messages` is lower in `follower` mode in all 100
    pairs;
  - at jitter 1 without loss, it is lower in at least 90 of 100 pairs, and its
    mean is lower.

**Exploratory, with no prediction:**
- The pipeline under loss: unfinished runs, finish times per window, how often
  a wider window finishes later, and reordering.
- Session sizes with jitter and with loss, where a write without its success
  holds the floor down.
- Retries: `client_requests` per window and condition.
- Reads under loss: reads answered, and both comparisons of H6.
- Why the leader's load in `read-index` mode falls with jitter (see below).

**Known before registration:**
- The unit tests. Among them, the demos at seed 0 (golden masters checked by
  hand: `pipeline-1`, `pipeline-4`, `readers-read-index`, and
  `readers-follower`), reordering over development seeds 1–10 at jitter 2, and
  stale reads over seeds 1–5 with loss in four configurations.
- The packaged fixture `experiment-clients-v111.plan` (seeds 1–2).
- **Development runs of both plans on seeds 1–100**, which shaped these
  hypotheses:
  - Pipeline: 0 violations and 0 duplicates. At jitter 0, every finish was
    40 + 128/`W` or 4 more, with the same difference across a seed's windows;
    nothing reordered, and sessions of `W` (16 for `W` = 1). The first leader
    came by t=38. At jitter 2 without loss, runs with any reordering: 0, 61,
    97, and 100 for `W` = 1, 2, 4, and 8 (means 0, 0.91, 3.06, and 6.57); a
    wider window finished strictly sooner in all 300 pairs, by at least 17
    ticks. Under loss: two unfinished runs at `W` = 1, and `W` = 8 finished
    later than `W` = 4 in 3 of 100 pairs. Sessions at jitter 2 were `W` except
    one run with 3; under loss, from 1 to 16.
  - Readers: 0 violations, 0 stale reads, and all 36 reads answered in all 600
    runs. At jitter 0, the pairs were (288, 600) in 24 seeds, (336, 600) in 15,
    and (336, 496) in 61. Follower reads took longer in all 200 loss-free
    pairs and 96 of 100 lossy ones. The busiest server handled fewer messages
    in all 200 loss-free pairs (ratio 0.51–0.61 at jitter 0, 0.55–0.99 at
    jitter 1, 13 above 0.9) and in 96 of 100 lossy ones.
  - The demo traced on seeds 1–8 at jitter 0 matched the leader rule above:
    n1 gives (288, 600), n5 (336, 600), and n2–n4 (336, 496).
  - Seed 91 traced at jitter 0 and 1 in `read-index` mode: the leader sent 444
    `AppendEntries` at jitter 0 and 315 at jitter 1. At jitter 0 the twelve
    queries of a window arrive in one tick, and their probe rounds overlap a
    write. Every reply that shows a follower behind brings another
    `AppendEntries`, since the leader resends from `nextIndex`. This is why
    jitter 1 brings the two modes closer, and why H6 asks less there.
  - The readers' timeout was raised from 20 to 40 during development: at 20 a
    follower read that waits for the next request took exactly the timeout,
    and the timer, scheduled first, won the tie.

None of these used seeds 101–200.

**Counterexamples:**
- H0: any violation, duplicate, or stale read.
- H1: fewer than 90 qualifying seeds, or a qualifying seed with another
  finish, a `d` that differs between windows, a reordered write, or another
  session size.
- H2: a reordered write with `W` = 1.
- H3: a count below its bound, or a mean that does not rise.
- H4: a pair that finishes no sooner with the wider window.
- H5: fewer than 90 qualifying seeds, a qualifying seed with another value or
  the pair (288, 496), or a loss-free run with fewer than 36 reads answered.
- H6: a loss-free pair where follower reads are not slower; a jitter-0 pair
  where they are not lighter; fewer than 90 lighter at jitter 1, or a mean that
  is not lower.

## Method and controls

- **Plans:**
  - [exp-0026-pipeline.plan](data/exp-0026-pipeline.plan): four windows,
    jitter 0 and 2 without loss and jitter 2 at 50‰, seeds 101–200, 1200 runs.
    It measures clients and sessions.
  - [exp-0026-readers.plan](data/exp-0026-readers.plan): two modes, jitter 0
    and 1 without loss and jitter 1 at 50‰, seeds 101–200, 600 runs. It
    measures clients, reads, and load.
- **Pairing** uses the run table's identity columns: the seed, jitter, and
  loss, across the windows (H1, H4) or the modes (H5, H6).
- **The leader's identity** is not a column. H1 and H5 predict which values
  occur, not which seed gives which; the pairs across windows and modes check
  that one election explains them.
- **The run:** the plans and these hypotheses are committed and pushed before
  the first run. The run is from a clean worktree at that commit, and the
  datasets are committed separately.

## Results

Not run yet.
