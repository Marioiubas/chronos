---
title: "EXP-0040 — Reads that follow what a client has seen"
type: experiment
status: verified
created: 2026-11-03
updated: 2026-11-04
tags: [chronos]
---

# EXP-0040 — Reads that follow what a client has seen

## Question and hypothesis

[ADR-0036](../05-decisions/0036-reads-that-follow-what-a-client-has-seen.md)
lets a client carry the highest log index it has seen. Two questions, from
[ADR-0028](../05-decisions/0028-fifo-client-order.md)'s open item ("Ordering
reads with writes") and
[EXP-0039](EXP-0039-servers-in-regions.md)'s finding that serializable reads at
a near server can be stale:

1. How often does a client that has just written a key, then reads it at its
   near server, miss its own write, and does carrying what it has seen remove
   that at the cost of a short wait rather than a trip to the leader?
2. What does it leave: reads of other clients' writes that are still stale
   (the guarantee is per client)?

**Scenario:** the `read-back` demo (ADR-0036 item 10): five servers, four
clients n6–n9 (exactly once, window 1, from t=40, timeout 40), each writing its
own key (`a`–`d`) six times, each write followed by a read of it; horizon
t=500. Client `i` sits with server `i` and reads there in `follower` and
`serializable` modes (homes n1–n4: regions `a`, `b`, `b`, `a` under `abbaa`).
Arms: `read-index`, `follower`, and `serializable`, each without and with what
the clients have seen (the `-seen` names). Placed as in EXP-0039: regions
`abbaa`, 2 ticks within a region and `f` = 2, 4, or 8 between two; far 2 is the
control (every link 2 ticks). The plan also runs EXP-0039's five readers arms
first, as the control.

### Mechanisms, derived from the rules before registration

At jitter 0 without loss. A **qualifying** run has `first_leader_tick` < 40 and
`leader_terms` = 1; `n` = 2 (the near latency), `H` = 8 (the heartbeat).

- **Reads at the leader:** each takes `2·d(c, L) + M(L)`, where `M(L)` is the
  leader's round to its nearest majority: 4 for a leader in `a`, `2f` for one in
  `b`. Every client learns the leader from its first write, so no read is
  refused: `read_ticks` = **24f + 144** with the leader in `a` (n1, n4, n5) and
  **72f + 48** in `b` (n2, n3).
- **Serializable reads:** every read 2 + 2 = 4 ticks: **96**. A read misses its
  client's write when it reaches home before the leader's next AppendEntries
  that carries the commit. The leader sends one at least every heartbeat, and
  its other sends are not aligned with a client's completion, so misses are
  common at every far latency.
- **With `seen`:** the client hears of its write's commit `d(L, c)` ticks after
  it, and its read reaches the home `n` ticks later; the leader's first
  AppendEntries after the commit leaves within `H` ticks and reaches the home,
  as far from the leader as the client, `d(L, F)` ticks later. So the home holds
  the read at most `H − n` = 6 ticks: 4 to 10 ticks per read, `read_ticks`
  between **96 and 240**, whatever `f`. The linearizable arms already read at
  or above anything their client has seen (ADR-0036 item 5), so with `seen`
  they are the same runs, message for message but for the `seen` and `index`
  fields.
- **What `seen` leaves:** a read can still miss a write another client
  completed before it began (`stale_reads`, measured against every completed
  write), because no server waits for what another client has seen.

### Hypotheses, committed before any run

"Per read" is `read_ticks / client_reads`. A **group** is one scenario at one
far latency in one condition (100 runs). A **pair** is two runs with the same
seed, far latency, and condition. Loss-free conditions are jitter 0 and jitter
1 without loss.

- **H0 (safety):** `violations` = 0 and `client_duplicates` = 0 in every run
  of every arm. *Counterexample:* any run otherwise.
- **H1 (control):** below their provenance lines, the runs table's first 4501
  lines cut to their first 37 columns, and the summary's first 46 lines cut to
  their first 115 columns, equal EXP-0039's committed held-out regions tables,
  `docs/06-experiments/data/exp-0039-regions-runs.csv` and
  `exp-0039-regions-summary.csv` (committed at `8263832`),
  line for line. EXP-0040 is not run before those tables are committed.
  *Counterexample:* any differing line.
- **H2 (the linearizable arms ignore `seen`):** every `read-back-read-index-seen`
  and `read-back-follower-seen` row equals the `read-back-read-index` and
  `read-back-follower` row of its pair in every column but `scenario`.
  *Counterexample:* any differing cell.
- **H3 (serializable reads miss their own writes):** in `read-back-serializable`,
  `missed_own_writes` > 0 in at least 60 runs of each of the nine groups.
  *Counterexample:* fewer in any group.
- **H4 (`seen` removes the misses, by holding exactly there):** in
  `read-back-serializable-seen`, `missed_own_writes` = 0 and `backward_reads` =
  0 in every run. In the six loss-free groups, among seeds whose
  `read-back-serializable-seen` row has `accepted` = `client_completed` =
  `client_commands` (every write appended once and acknowledged: none appended
  twice), `held_reads` > 0 exactly where the same seed's
  `read-back-serializable` row has `missed_own_writes` > 0; seeds the condition
  excludes are reported. *Counterexample:* a missed or backward read in the
  `-seen` arm; one included loss-free pair with a hold and no miss, or a miss
  and no hold.
- **H5 (timing at jitter 0):** `read-back-serializable` has `read_ticks` = 96 in
  every run; `read-back-serializable-seen` has `read_ticks` between 96 and 240 in
  every run with one leader term and 24 reads. *Counterexample:* any run outside.
- **H6 (cheaper than a linearizable read):** per read,
  `read-back-serializable-seen` < `read-back-read-index` and <
  `read-back-follower` for every seed in the six loss-free groups; at 50‰ loss,
  < `read-back-read-index` in at least 75, 85, and 90 runs at far 2, 4, and 8,
  and < `read-back-follower` in at least 90 at each. *Counterexample:* one
  loss-free pair otherwise; fewer lossy runs.
- **H7 (reads at the leader, by leader):** at jitter 0, every qualifying
  `read-back-read-index` run is on its formula (24f + 144 with first leader n1,
  n4, or n5; 72f + 48 with n2 or n3), and at least 95, 80, and 70 runs qualify
  at far 2, 4, and 8. *Counterexample:* one qualifying run off its formula, or
  fewer qualifying runs.
- **H8 (per client only):** `read-back-serializable-seen` has `stale_reads` > 0
  in at least 60 runs at far 8 with jitter 1, and in at least 60 at far 8 with
  loss. *Counterexample:* fewer in either group.

**Which claims rest on what.** H0, H2, H4 (with its condition), H5, and H7's
formula are exact claims from the mechanisms: a single counterexample refutes
them. H6's loss-free part is a claim with a development margin, not a
derivation: per read, a read at the leader takes at least 8 ticks at jitter 0
and a held serializable read at most 10, so only the averages separate them; in
development the smallest margin per read was 3.5 ticks (far 2, jitter 0) and
3.58 (far 2, jitter 1) against `read-index`, and 6.5 against `follower`. H3,
H6's lossy part, H7's counts, and H8 are counted thresholds: the chance that a
new group of 100 falls below a registered count, under a Beta-binomial
predictive with a Jeffreys prior updated by the development count, is at most
6.4e-3 for each (H3 2.3e-3 at 78; H6 lossy 3.7e-3, 6.4e-3, 8.1e-5; H7 4.3e-3,
1.0e-3, 4.2e-3; H8 5.3e-7, 3.9e-6).

**H4's possible counterexample, stated before the run.** A `-seen` run and its
twin are the same run up to the first hold (the same messages but for the
`seen` and `index` fields, so the same draws), and the twin answers that read
below what its client had seen. That is a missed own write unless the client's
`seen` came from an earlier answer (a backward read: none in development) or
from a success that named a later copy of a retried write, above its first
execution. A retry needs either the client's 40-tick timeout, which no
loss-free development run at this timing reached, or a leader change with a
write in flight: the old leader never answers it, and the new one appends the
retry again and names the later copy's index. Both append a write twice, which
the condition excludes (`accepted` counts every client entry a leader appended,
and with every write acknowledged each was appended at least once, so `accepted`
= `client_commands` leaves none appended twice). With it the pairing is
exact: before the first hold every serializable read is answered at once at its
home, whose applied index never falls without a crash, so the first hold's
`seen` is the first execution of its client's own write, which the twin's
answer misses; and a run without a hold is its twin, which then missed nothing.
Under loss a write is often appended twice (71 to 75 runs of 100 per lossy
group in development; at far 4, seed 30, a run held a read and its twin missed
none), so the pairing is registered for loss-free groups only.

**Not hypotheses (reported as found):** the means of `read_ticks` and
`held_reads` (the cost), `busiest_messages`, `sent`, `far_messages`, the means
of `stale_reads`, values under loss beyond H6, how many follower reads finish
at far 8 (EXP-0039's tie at the minimum timeout), runs with more than one
leader term, and the seeds H4's condition excludes.

**Known before registration:**
- EXP-0039's development tables, which H1 reproduces by construction: the
  readers demos do not change, and ADR-0036 changes no message of a client
  without `seen`.
- The hand derivations above and the unit tests: `ReadBackScenarioTest` at seed
  0 (192 uniform; 24f + 144 at f = 2, 4, 8; seed 10, far 8, n3 leading: 624;
  serializable 96 with 3 missed own writes uniform and 5 at far 8; with `seen`
  at far 8: 3 holds, 101 read ticks, none missed), the fixture `read-back
  serializable seen=on regions=abbaa far=8`, and the fixture plan
  `experiment-seen.plan` on seeds 1–2.
- Development runs of the plan on seeds 1–100 by the planner, the plan's
  auditor, and the builder, identical below the provenance line, which set the
  thresholds: H0 0 and 0 in 9900 runs; H1 both diffs empty against EXP-0039's
  development tables; H2 900 of 900 for each arm; H3 78 to 100 (smallest: far
  2, jitter 0); H4 0 missed and 0 backward in 900 runs, 600 of 600 loss-free
  pairs, none excluded; H5 300 of 300, and with `seen` 96–108, 97–140, 97–140
  at far 2, 4, 8; H6 600 of 600 loss-free pairs against each arm, lossy 89, 95,
  100 against `read-index` and 100, 100, 100 against `follower`; H7 every
  qualifying run on its formula, 100, 94, 85 qualifying; H8 89 and 87. Jitter-0
  means:

  | far | read-index | follower | serializable | serializable, `seen` | held reads (`seen`) | missed own writes (no `seen`) |
  |---|---|---|---|---|---|---|
  | 2 | 192.00 | 267.60 | 96.00 | 103.00 | 2.34 | 3.54 |
  | 4 | 268.80 | 346.32 | 96.00 | 111.12 | 5.15 | 4.35 |
  | 8 | 370.56 | 690.48 | 96.00 | 103.51 | 2.87 | 5.30 |

  At jitter 1 without loss `seen` cost 7.5, 6.65, and 9.6 ticks over 24 reads
  (127.40 against 119.90, 126.40 against 119.75, 129.40 against 119.85 at far
  2, 4, 8); at 50‰ loss 17.3, 13.7, and 15.3. `stale_reads` means with `seen`
  0.00, 0.09, 0.06 at far 2, 0.10, 0.35, 0.16 at far 4, and 0.22, 2.11, 1.61 at
  far 8 by condition. Runs with a stale read under `seen` (another client's
  write missed) by condition: far 2: 0, 8, 6; far 4: 5, 24, 13; far 8: 7, 89,
  87 (without `seen`: 0, 41, 50; 0, 54, 41; 7, 93, 90). The longest tracked
  serializable read at jitter 0 took exactly 10 ticks at far 2, 4, and 8 (the
  plan's auditor), the bound `n + H`.
- Why `seen` raises `sent` and `busiest_messages` though it adds no message
  type (far 2, jitter 0, with `seen` against without: `sent` 1204.5 against
  951.6, `busiest_messages` 1155.8 against 902.9): a held read delays its
  client's next write, which then reaches the leader alone instead of in the same tick as the other clients'
  writes. After each success from a follower a leader sends it every entry above
  its match index ([ADR-0009](../05-decisions/0009-replication-recovery-partitions.md)
  item 7, `nextIndex = matchIndex + 1`, and `RaftNode.onAppendReply`; the
  clarification under item 5), entries still in flight included, so writes that
  arrive in different ticks are sent more than once. At seed 0 on the uniform
  mesh: 158 more `AppendEntries` and 158 more `AppendReply`, all between t=50 and
  t=150; 210 repeats of an identical (follower, previous index, entries)
  `AppendEntries` against 24 without `seen`; client messages equal (24 each).
- Neighbouring timings and far latencies (the planner's development runs, seeds
  1–100; minimum election timeout 18 and 22 with heartbeat 8, heartbeat 7 and 9
  with timeout 20–40, each at far 2 and 8; far 3, 5, 6 at 20–40/8; 19 800 runs):
  0 violations and 0 duplicates; H2 600 of 600 in every cluster; H3 at least 78
  (far 2, jitter 0, every timing) and otherwise 90 to 100; H4 no missed or
  backward read, and 200 of 200 loss-free pairs in every cluster, although at
  timeout 18–38, far 8, seed 39 (jitter 0 and 1) a leader change appended two
  writes twice (26 entries for 24 commands; the pairing held there, and H4's
  condition would exclude those seeds); H5 serializable 96 in every jitter-0
  run, and with `seen` within [96, 24·(2 + H)] (216 at heartbeat 7, 264 at 9) in
  every one-term run (at most 154, far 5); H6 every loss-free pair, lossy 89 at
  far 2 in every timing, 93, 96, 98 at far 3, 5, 6, 100 at far 8 (`follower`:
  100 everywhere); H7 every qualifying run on its formula (78 to 100
  qualifying, 78 at far 8 with 22–42); H8 at far 8 with jitter 1 and with loss
  84 to 91 and 78 to 83 (at far 5, 60 and 37: H8 is registered only at far 8).
- Searches of random fault stories with tracking clients in every read mode on
  random regions, under crashes, partitions, membership changes, transfers,
  chunked snapshots, leases with drift, and sessions: the planner's (16 000
  stories, seeds 1–100: no violation; 695 902 held serializable reads), and the
  plan's auditor's (5000 stories, seeds 1–100, each run twice, with checks at
  the message level: no answer below its query's `seen`, every tracked request
  carrying exactly the highest index its client had been given, every success
  to a tracked request naming the index its leader applied it at; 0 bad; a
  family that breaks leases on purpose held 685 lease reads and 859 local reads
  and served them by ReadIndex, none answered below `seen`).

None of these used seeds 101–200.

## Method and controls

- **Plan:** [exp-0040-read-back.plan](data/exp-0040-read-back.plan), seeds
  101–200, 9900 runs.
- **Precondition:** EXP-0039's held-out regions tables are committed; H1 names
  their commit at pre-registration.
- **Commands,** from a clean worktree at the pre-registration commit:

  ```sh
  java tools/Chronos.java build
  java -jar build/chronos.jar report docs/06-experiments/data/exp-0040-read-back.plan OUT
  ```
  The CSVs are copied into `docs/06-experiments/data/` and committed separately;
  the charts are not committed.
- **H1's check, before any other hypothesis is read** (D =
  `docs/06-experiments/data`):

  ```sh
  for T in runs summary; do
      N=$(tail -n +2 D/exp-0039-regions-$T.csv | wc -l)
      C=$(head -2 D/exp-0039-regions-$T.csv | tail -1 | tr ',' '\n' | wc -l)
      diff <(tail -n +2 D/exp-0039-regions-$T.csv) <(tail -n +2 OUT/exp-0040-read-back-$T.csv | head -n "$N" | cut -d, -f1-"$C")
  done
  ```
  N is 4501 and 46, C 37 and 115; both diffs must be empty.
- **H2's and H4's checks:** join the rows of the named scenarios on (seed, far,
  jitter, loss).
- **The run:** the plan and these hypotheses are committed and pushed before the
  first held-out run.

## Results

Run on 2026-11-04 from a clean worktree at the pre-registration commit
`201029a` (pushed before the run), with Eclipse Temurin `25.0.4.1+1-LTS` on Linux
6.18, source digest `80fda791…`. 9900 runs; datasets committed as `b1d8f03`
([runs](data/exp-0040-read-back-runs.csv) and
[summary](data/exp-0040-read-back-summary.csv)). H1's two diffs were run first
and were empty. The hypotheses were then read with a scratch script that
applies each one as written.

| Hypothesis | Verdict | What the data show |
|---|---|---|
| H0 | Supported | 0 violations and 0 duplicate executions in 9900 runs |
| H1 | Supported | Both diffs empty: the run table's first 4500 rows cut to 37 columns and the summary's first 45 rows cut to 115 columns equal EXP-0039's committed regions tables (`8263832`) |
| H2 | Supported | Every `-seen` row of the two linearizable arms equals its twin in every column but `scenario` (900 and 900) |
| H3 | Supported | Runs with a missed own write in `read-back-serializable`: 81 to 100 of 100 per group (81, 99, 99 at far 2; 100, 95, 100 at far 4; 100, 98, 99 at far 8; at least 60) |
| H4 | Supported | No missed or backward read in the 900 `read-back-serializable-seen` runs; in the six loss-free groups a hold exactly where the twin missed in every included pair (100, 100, 100, 100, 100, and 98 of 98; two seeds excluded at far 8, jitter 1, see below) |
| H5 | Supported | `read-back-serializable` took 96 ticks in all 300 runs at jitter 0; with `seen`, 96 to 108, 97 to 136, and 97 to 140 at far 2, 4, 8 (100 runs each, all with one leader term and 24 reads) |
| H6 | Supported | Per read, `seen` was cheaper than reads at the leader and follower reads in all 600 loss-free pairs each (smallest margins 3.5 and 6.5 ticks per read, far 2, jitter 0); at 50‰ cheaper than reads at the leader in 92, 98, 99 runs (at least 75, 85, 90) and than follower reads in 100, 100, 100 (at least 90) |
| H7 | Supported | Qualifying `read-back-read-index` runs at jitter 0: 100, 94, and 85 at far 2, 4, 8 (at least 95, 80, 70), every one on its leader's formula |
| H8 | Supported | `read-back-serializable-seen` had a stale read in 92 runs at far 8 with jitter 1 and in 83 with loss (at least 60) |

**Reported as found, with no prediction:**
- **The cost** (means at jitter 0, far 2, 4, 8): `read_ticks` 96, 96, 96 without
  `seen` and 103.08, 111.18, 104.82 with it, against 192.00, 267.84, 379.20 for
  reads at the leader and 268.80, 345.36, 698.48 for follower reads;
  `held_reads` 2.43, 5.28, 3.13 per run. At jitter 1 without loss `seen` cost
  8.2, 6.5, and 10.0 ticks over 24 reads (127.88 against 119.66, 126.10 against
  119.58, 129.69 against 119.71); at 50‰, 15.6, 13.7, and 16.6.
- **H4's excluded seeds:** in the loss-free groups, two at far 8 with jitter 1
  (116 and 159), each with more than one leader term and a write appended twice;
  both held a read where the twin missed one. Under 50‰ the condition excluded
  72, 73, and 78 runs of 100, and the hold and the miss still paired in all 100
  runs of each lossy group.
- **Stale reads with `seen`** (other clients' writes, which `seen` does not
  cover): means 0.00, 0.06, 0.08 at far 2, 0.05, 0.23, 0.19 at far 4, and 0.40,
  2.09, 1.40 at far 8 (jitter 0, jitter 1, 50‰), in 0 to 92 runs of 100 per
  group against 0 to 94 without `seen`.
- **`sent` and `busiest_messages`** at far 2, jitter 0: 1230.1 and 1180.6 with
  `seen` against 951.9 and 902.3 without (a held read delays its client's next
  write, which then reaches the leader alone).
- **`far_messages`** with `seen` against without: 799.8 and 711.6 at far 4, 882.0
  and 858.5 at far 8 (jitter 0).
- **Follower reads finishing at far 8:** all 24 reads in 85 runs at jitter 0
  and 81 at jitter 1 (EXP-0039's tie at the minimum timeout); every run at far
  2 and 4.

**What this does not show.** One placement (`abbaa`), one timing, four clients
on their own keys; the guarantee is per client and about indexes, not values;
a held read at a server that never catches up stays for the run; finite seeded
runs, not a proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-11-03 | — | Planned; hypotheses committed before the first run |
| 2026-11-04 | `23b7aee` | Pre-registered: the record with the build audit's correction to H4's condition and H1 naming EXP-0039's committed tables (`8263832`), and the plan, pushed before any run on seeds 101–200 |
| 2026-11-04 | `201029a` | Run on seeds 101–200 from the pre-registration commit (datasets `b1d8f03`): H0–H8 supported |

[EXP-0039](EXP-0039-servers-in-regions.md) ·
[ADR-0036](../05-decisions/0036-reads-that-follow-what-a-client-has-seen.md) ·
[Experiments](index.md)
