---
title: "EXP-0026 — Several writes in flight, and reads at followers"
type: experiment
status: verified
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

Run at `314b110` from a clean worktree, Temurin 25.0.4.1+1, Linux 6.18: 1800
runs in about 7 seconds. Datasets: `exp-0026-pipeline-*.csv` and
`exp-0026-readers-*.csv` (runs, summary) in [data](data/), committed at
`30db84a`. All five charts were looked at.

| Hypothesis | Result |
|---|---|
| H0 safety | **Supported:** 0 violations and 0 duplicate executions in 1800 runs; 0 stale reads in 600 |
| H1 a window at jitter 0 | **Supported:** all 100 seeds qualified; the finish was exactly 40 + 128/`W` in 22 seeds and 4 ticks more in 78, the same for every window of a seed; nothing reordered; sessions of `W` (16 for `W` = 1) |
| H2 one at a time is never reordered | **Supported:** no reordered write in all 300 runs with `W` = 1 |
| H3 reordering grows with the window | **Supported:** runs with any reordering 0, 62, 100, and 100 for `W` = 1, 2, 4, and 8; means 0, 0.88, 3.01, and 6.90 |
| H4 a wider window finishes sooner | **Supported:** all 600 loss-free comparisons strictly sooner, by at least 16 ticks at jitter 0 and 19 at jitter 2 |
| H5 reads at jitter 0 | **Supported:** all 100 seeds qualified; pairs (336, 496) in 58, (288, 600) in 22, (336, 600) in 20, never (288, 496); 36 of 36 reads in all 400 loss-free runs |
| H6 latency for load | **Supported:** follower reads slower in all 200 loss-free pairs; lighter in all 100 at jitter 0 (ratio 0.52–0.61) and all 100 at jitter 1 (0.55–0.98, mean 849.88 against 612.52) |

The 22 seeds where n1 leads are the same in both plans: one election explains
the finish times and the read ticks.

**A window of writes, mean over 100 seeds (range):**

| Window | Finish, jitter 0 | Finish, jitter 2 | Finish, jitter 2, 50‰ | Runs reordered (jitter 2 / 50‰) | Mean reordered | Sessions (jitter 2 / 50‰) | Requests (jitter 2 / 50‰) |
|---|---|---|---|---|---|---|---|
| 1 | 171.12 (168–172) | 230.28 (214–253) | 275.09 (221–390) | 0 / 0 | 0 / 0 | 16 / 16 | 16.90 / 20.01 |
| 2 | 107.12 (104–108) | 138.25 (127–163) | 165.15 (131–234) | 62 / 84 | 0.88 / 1.39 | 2–3 / 1–6 | 17.80 / 20.99 |
| 4 | 75.12 (72–76) | 92.81 (85–119) | 113.78 (87–181) | 100 / 99 | 3.01 / 3.16 | 4–6 / 1–14 | 19.60 / 22.84 |
| 8 | 59.12 (56–60) | 70.48 (62–95) | 94.24 (64–165) | 100 / 100 | 6.90 / 6.51 | 8 / 1–16 | 23.18 / 26.55 |

**Reads, mean over 100 seeds (range); every run answered all 36 reads:**

| Mode | Condition | Read ticks | Ticks per read | Busiest server's messages |
|---|---|---|---|---|
| read-index | jitter 0 | 325.44 (288–336) | 9.04 | 986.50 (964–1010) |
| follower | jitter 0 | 539.68 (496–600) | 14.99 | 569.14 (504–614) |
| read-index | jitter 1 | 389.02 (327–519) | 10.81 | 849.88 (702–1002) |
| follower | jitter 1 | 653.36 (568–784) | 18.15 | 612.52 (520–716) |
| read-index | jitter 1, 50‰ | 641.23 (380–1465) | 17.81 | 784.26 (675–933) |
| follower | jitter 1, 50‰ | 911.95 (618–1235) | 25.33 | 634.35 (510–811) |

**Exploratory answers:**
- **The pipeline under loss.**
  - All 400 lossy runs finished all 16 writes (two did not in development).
  - A wider window finished sooner in every pair from 1 to 2 and from 2 to 4.
    Window 8 finished later than window 4 in 2 of 100 (seeds 137 and 175).
  - Seed 175, traced:
    - Two of window 8's refusals at t=42–43 were lost, so those writes waited
      out the 20-tick timeout.
    - A success lost at t=67 cost two more timeouts (t=78 and t=98).
    - Window 8 made 29 requests, against window 4's 23.
  - The finish is the slowest write's, and a wider window has more writes in
    flight to lose.
  - 5–11 runs per window saw a second leader term.
- **Sessions.**
  - At jitter 2 without loss, the sessions held `W` numbers, except one run of
    3 at `W` = 2 and one of 6 at `W` = 4. In those runs a write's success came
    late and held the floor down.
  - Under loss they ranged from 1 to 16: a write without its success keeps
    every number executed since.
  - Seed 105 at `W` = 2, traced, gave a session of 1:
    - the first request for write 16 carried floor 15 and was lost;
    - by its retry at t=190, write 15 had its success, so the retry carried
      floor 16;
    - the session forgot 15, as it does for any request that applies, a
      duplicate included.
- **Retries.**
  - At jitter 0 the client made 16 + 0.78`W` requests on average: the refused
    first window, in the 78 seeds where n1 did not lead.
  - Jitter 2 added a few timeouts, and loss more: up to 62 requests at
    `W` = 8.
- **Reads under loss.** Every run answered all 36 reads. Follower reads were
  slower in 97 of 100 pairs and lighter in 96.
  - The three faster (seeds 152, 159, and 164, traced): the read-index runs hit
    more 40-tick retry timeouts, 11, 11, and 23 against 6, 5, and 7.
  - The four heavier (seeds 111, 156, 158, and 166, traced): n4 led in each, so
    the third reader read at the leader in both modes. The followers also gave
    up 1–4 read-index requests and sent 16–23 instead of 12.
  - 2 read-index runs and 7 follower runs saw a second leader term.
- **Why jitter lightens the leader in `read-index` mode.**
  - The leader runs a probe round for each query: 36 rounds, against 18–24
    requests and direct queries in `follower` mode.
  - At jitter 0, the queries of a window arrive in one tick, and their rounds
    overlap a write. Every reply that shows a follower behind brings a resend.
  - Seeds 101–103, traced: the read-index leader sent 444 `AppendEntries` at
    jitter 0 and 323–432 at jitter 1. In `follower` mode it sent 252–264 and
    268–328.
  - So the saving shrinks with jitter: 42% fewer messages at the busiest
    server at jitter 0, 28% at jitter 1, and 19% under loss (ratios of means).

## Analysis and limitations

- **A window buys throughput, not order.**
  - Eight writes in flight finished 2.9 times sooner than one at jitter 0 (59
    against 171 ticks) and 3.3 times sooner at jitter 2.
  - But every jitter-2 run with `W` ≥ 4 executed some writes out of order, and
    an earlier write can then overwrite a later one (ADR-0022, item 5).
  - A client that needs its own writes in order must keep one in flight. A
    system can promise FIFO client order instead, as Zab does (§11.1.2); Raft
    as described does not.
- **Floors keep sessions to a window only while writes complete promptly.** A
  floor is the client's oldest write without a success when it sends, so one
  slow write keeps every number executed since. Without a floor (`W` = 1) a
  session here keeps every number it executed (ADR-0016, item 6), where the
  dissertation's client with one request at a time needs only its latest
  (§6.3).
- **Follower reads trade latency for the leader's load.**
  - A read took about 1.7 times as long at a follower (15 against 9 ticks at
    jitter 0, 18 against 11 at jitter 1).
  - The busiest server handled 42% fewer messages at jitter 0.
  - The saving comes from the follower batching waiting queries into one
    request and answering them itself. The same batching makes queries that
    arrive meanwhile wait for the next request (20 ticks instead of 12).
  - The leader still confirms its leadership for every request (§6.4).
- **Limits:**
  - Five servers, latency 2, one writer and three readers in fixed places.
  - The leader runs one probe round per query or request and does not batch
    its own queries (ADR-0018). A leader that batched them would make
    `read-index` mode lighter than measured here.
  - The leader resends from `nextIndex` with every reply that shows a follower
    behind, which adds duplicate messages (as in EXP-0025).
  - `busiest_messages` counts messages, not their size or the work they cost.
  - Lease-based reads (§6.4.1) are not modelled.
  - Finite seeded runs are evidence, not proof.
