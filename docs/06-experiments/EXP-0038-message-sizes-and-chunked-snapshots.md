---
title: "EXP-0038 — Message sizes, snapshots in chunks, and no snapshot for a follower one reply behind"
type: experiment
status: verified
created: 2026-10-27
updated: 2026-10-28
tags: [chronos]
---

# EXP-0038 — Message sizes, snapshots in chunks, and no snapshot for a follower one reply behind

## Question and hypothesis

[EXP-0024](EXP-0024-snapshots-catch-up.md) left two questions open: what a
snapshot costs against the entries it replaces when messages have sizes, and
what it costs to send a snapshot to a follower that is only a reply behind.
[ADR-0034](../05-decisions/0034-message-sizes-and-chunked-snapshots.md) gives
messages sizes in records, an optional bandwidth, snapshots in chunks, and an
optional rule that anchors an `AppendEntries` at the snapshot for such a
follower. Two questions:
1. **The anchor.** On EXP-0024's own plan, which snapshots does the anchor
   spare, and does it ever cost one?
2. **Sizes.** With a bandwidth of 2 records per tick, what do whole and chunked
   snapshots cost in records and in catch-up time, for a state that stays small
   (four keys) and one that grows with the log (a key per write)?

The dissertation motivates both (Ongaro 2014, Figure 5.3 and §5.1) but gives no
numbers for a setting like this.

**Scenario:** EXP-0024's `catch-up` demo. Five servers, a writer on n6, latency
2, election timeout 20–40, heartbeat 8, a 20-tick client timeout. The writer is
handed a write every 10 ticks from t=40, 36 writes: `a=1`, `b=2`, `c=3`, `d=4`,
`a=5`, … (`catch-up`), or `k01=1` … `k36=36` (`catch-up-wide`). At t=60, or the
first tick after with a leader (M), the server after the leader (C) crashes; it
recovers at M+240; the run ends at M+380.

### Part A: the anchor

**Arms:** EXP-0024's five thresholds (`T` = 0, 4, 8, 16, 32), each without
(`catch-up`, EXP-0024's arm) and with the anchor (`catch-up-anchor`); jitter 0
and 1 without loss, jitter 1 at 100‰; seeds 101–200: 3000 runs.

**Mechanism, derived from the rules before registration** (jitter 0, M = 60;
EXP-0024's mechanism holds for the plain arm):
- **The rule.** A leader sends the anchored `AppendEntries` instead of a
  snapshot to a peer whose next index is at or below its snapshot only if it
  already sent that peer an `AppendEntries` reaching the snapshot's index in its
  term, had no refusal since, and heard from it within 20 ticks.
- **During the outage.** C's last answer reaches the leader shortly before
  t=60 (at seed 0 it is sent at t=57 and arrives at t=59), so C qualifies
  through about t=78. The leader sends C every entry from its next index (at
  most 4) in each message, so it has sent C the snapshot's index whenever it
  compacts. Only `T` = 4 compacts in that window (at index 4, t=66): its
  messages to C until the window closes are anchored instead of snapshots
  (t=67, 72, 75 at seed 0; the next, at t=82, is a snapshot), all dropped since
  C is down. `T` = 8 compacts first at t=106, after the window.
- **After the recovery.** C installs the leader's latest snapshot (24 at
  `T` = 4 and 8, 16 at `T` = 16) and acknowledges it; the leader then sends it
  the entries after the snapshot.
  - `T` = 4: the leader compacts at 28 at about t=306. If it has already sent C
    an `AppendEntries` reaching 28 (entries 25–28 after C's acknowledgement of
    24), C is one reply behind: the plain arm sends the snapshot at 28 (EXP-0024:
    two installs in 87 of 100 seeds), the anchored arm an `AppendEntries`
    anchored at 28, which C accepts. If the leader compacted at 28 before C's
    acknowledgement of 24 arrived, C really needs the snapshot at 28 in both
    arms. Which happens depends on the heartbeat's phase at the recovery.
  - `T` = 8, 16, 32 and 0: no compaction falls between C's acknowledgement and
    its catching up, and no live follower is ever one reply behind at jitter 0
    (EXP-0024), so no anchored message is ever sent: **the runs are identical**.
- **At jitter 1** followers one reply behind get snapshots in the plain arm
  (EXP-0024: at `T` = 32 in 14 runs). A follower that answers every heartbeat
  qualifies for the anchor, so the anchored arm sends them an `AppendEntries`
  instead, and without loss **only C installs, once at `T` = 8 and 16, never at
  `T` = 32**.
- **The anchor never adds an install:** it replaces a snapshot by an
  `AppendEntries` that either succeeds or is refused, and a refusal makes the
  next message the snapshot the plain arm would have sent. (A refusal costs one
  round trip; in a run where it happens, later compactions could fall
  differently, which is why HA4 is stated over loss-free runs.)
- **Under loss** a follower answers fewer heartbeats, so the window closes more
  often, but lost acknowledgements also leave live followers one reply behind
  more often; the anchor should spare many of those snapshots.

### Part B: sizes

**Arms:** `catch-up` and `catch-up-wide` × five clusters: no bandwidth with
`T` = 0 and `T` = 8; bandwidth 2 with `T` = 0, `T` = 8 sent whole, and `T` = 8
in chunks of 4 records; jitter 0 and 1 without loss, jitter 1 at 100‰; seeds
101–200: 3000 runs.

**Mechanism, derived from the rules before registration** (jitter 0, M = 60):
- **Records.** An `AppendEntries` carries one record per entry; a snapshot one
  per key plus one for n6's session. The narrow snapshot is always 5 records;
  the wide snapshot at index i is i records (i − 1 keys and the session): 8, 16,
  24.
- **Bandwidth 2** delays a message by ⌊records/2⌋ ticks. At jitter 0 a write's
  own message carries one entry, so the writer's timing is as without a
  bandwidth (at jitter 1 a follower one reply behind can get two entries, one
  tick more); full batches of 16 entries to C take 8 ticks more, a narrow
  snapshot 2, the wide snapshot at 24 twelve.
- **Without a bandwidth the width changes nothing on the wire:** every message
  is sent at the same tick with the same entries, only the snapshots' records
  differ.
- **What C costs in records.** During its outage the leader sends C a message
  with every heartbeat and every write (about 45 at seed 0), all dropped:
  - `T` = 0: up to 16 entries each (881 records in all at seed 0);
  - `T` = 8: a snapshot each once the leader compacts past C's next index (from
    t=106): 5 records narrow, 8–24 wide, so whole snapshots cost **fewer records
    than entries when the state is small and more when it grows with the log**;
  - chunks of 4: one chunk per message, at most 4 records, **fewer than the
    whole snapshot in both widths**.
- **What C costs in time** (`catch_up_ticks`, from its recovery until it has
  applied the index the leader had applied then, 27). Copies sent while C was
  down are already on their way at t=300:
  - whole snapshot: the first copy to arrive installs (narrow: sent at t=299,
    arriving t=303; wide: the copy sent at t=291 arrives t=305), then the
    entries after it;
  - chunks: the first chunk's copy arrives as the whole snapshot's would
    (narrow: ⌊4/2⌋ = ⌊5/2⌋ = 2, so at the same tick), then each further chunk
    needs a round trip: the narrow snapshot's second chunk costs **exactly one
    round trip, 4 ticks**; the wide one's five more cost about 30;
  - no snapshot (`T` = 0): C's next index stays at 4, so every message to C
    during the outage carries entries 4–19, which bandwidth 2 delays by 8
    ticks. The copy C receives first was sent up to 10 ticks before its
    recovery instead of up to 2; since the leader sends C something at every
    write (t=292, 302) and every heartbeat (8 ticks), it arrives at most 2
    ticks earlier than without a bandwidth. The next batch (8–9 entries) costs
    4 ticks more. So at jitter 0 **catching up from entries takes 2–4 ticks
    longer**; at jitter 1 a tick here and there can cancel that margin.
- **At jitter 1** every round trip takes 4–6 ticks; the comparisons above keep
  their direction where their margins exceed that (chunks against whole, the
  wide state's chunks), not where they are close (wide whole against entries
  at jitter 1; bandwidth against none from entries).
- **Service is unchanged:** without loss there is one leader, the writer's
  messages are not delayed at jitter 0, and every write completes.

### Hypotheses, committed before any run

**Part A** (pairs: threshold, jitter, loss, and seed; "identical" means equal in
every column but `scenario`):
- **HA0 (safety):** `violations` is 0 in all 3000 runs.
- **HA1 (the control):** each of the plan's five tables begins with EXP-0024's
  committed table of the same kind, below the provenance line, line for line:
  `exp-0024-runs.csv` (1501 lines with the header), `-summary` (16),
  `-timeline` (1501), `-timeline-summary` (16), `-series` (681).
- **HA2 (nothing to spare):** at jitter 0, for `T` = 0, 8, 16, and 32, every
  pair is identical (400 pairs).
- **HA3 (only the recovered server installs, as often as it must):** in all
  1000 loss-free anchored runs: `snapshots_installed` is 0 at `T` = 0 and 32, 1
  at `T` = 8 and 16, and 1 or 2 at `T` = 4; every one converges with 36 of 36
  writes.
- **HA4 (never more, mostly fewer):** in every loss-free pair the anchored run
  installs no more snapshots than the plain one; at `T` = 4, jitter 0, at least
  65 of the 100 anchored runs install exactly once (EXP-0024's plain arm: 13).
- **HA5 (under loss):** at jitter 1 and 100‰, summed over the 100 seeds, the
  anchored arm installs at most 75% as many snapshots as the plain arm, at each
  of `T` = 4, 8, and 16.

**Part B** (pairs: scenario, jitter, loss, and seed across clusters):
- **HB0 (safety):** `violations` is 0 in all 3000 runs.
- **HB1 (no bandwidth, no change):** every `catch-up` row at bandwidth 0
  (`T` = 0 and 8; 600 rows) equals EXP-0024's committed row of the same
  threshold, jitter, loss, and seed in every column the two tables share.
- **HB2 (width alone changes nothing on the wire):** at bandwidth 0, every
  `catch-up-wide` row equals its `catch-up` pair in every column but `scenario`,
  `records_sent`, and `snapshot_records` (600 pairs, loss included).
- **HB3 (a snapshot is cheaper than the entries only while the state is
  small):** without loss, at either bandwidth, `T` = 8 (whole) carries fewer
  records than `T` = 0 in every `catch-up` pair (400); at jitter 0 it carries
  more in every `catch-up-wide` pair (200).
- **HB4 (chunks carry fewer records):** without loss, chunks of 4 carry fewer
  records than the whole snapshot in every pair, both widths (400 pairs).
- **HB5 (chunks cost round trips):** without loss, `catch_up_ticks` is higher
  with chunks than whole in every pair at jitter 0 (both widths) and in every
  `catch-up-wide` pair at jitter 1 (300 pairs), and in at least 90 of the 100
  `catch-up` pairs at jitter 1; at jitter 0 in `catch-up` it is higher by
  exactly 4 (one round trip) in every pair.
- **HB6 (bandwidth slows catching up from entries):** without loss, at
  `T` = 0, `catch_up_ticks` is higher at bandwidth 2 than at 0 in every
  `catch-up` pair at jitter 0, by 2 to 4 ticks, and in at least 85 of the 100
  `catch-up` pairs at jitter 1. (The `catch-up-wide` pairs send the same
  messages and are not counted again.)
- **HB7 (service):** every loss-free run (2000) converges, completes 36 of 36
  writes, and has `leader_terms` = 1.

**Counterexamples:** HA0, HB0: a violation. HA1: any differing line. HA2: a
differing pair. HA3: a run otherwise. HA4: a pair with more installs anchored;
fewer than 65. HA5: a threshold above 75%. HB1, HB2: a differing pair (on the
named columns). HB3–HB5: a pair the other way or equal where every pair is
claimed; fewer than 90 for HB5's count; any difference other than 4 for HB5's
exact part. HB6: a jitter-0 pair not higher by 2–4; fewer than 85 at jitter 1.
HB7: a run otherwise.

**Exploratory, with no prediction:**
- Part A: which snapshots the anchor spared at jitter 1 (C's or live
  followers'); the entries it adds instead (`entries_sent`); under loss,
  convergence and installs by threshold.
- Part B: records and catch-up at jitter 1 for the wide state, whole against
  entries; under loss, convergence (EXP-0024: about a quarter) and how missing
  `catch_up_ticks` are (a server that crashed again or did not catch up); the
  `applied_spread` series.

**Known before registration:**
- The unit tests, among them the demos at seed 0 checked by hand (`catch-up
  snapshot=4 anchor=on`: one install, at t=301, against two; `catch-up wide=on
  snapshot=8 chunk=4 bandwidth=2`: six chunks, the install at t=333, catch-up 40
  ticks, 530 records against 958 whole), property tests under faults, and the
  fixture plan `experiment-sizes.plan` (seeds 1–2).
- EXP-0024's committed rows, which HA1 reproduces by construction and HB1 on
  shared columns. A jar built from `47dc664` (whose source digest is the one in
  EXP-0024's committed provenance line) and the jar of the v1.23 planning base
  give identical EXP-0024 tables on seeds 1–100: nothing since v1.9 changed
  this scenario there. EXP-0024's published rows also settle a residual path:
  the first leader came by t=37 at jitter 0 and by t=56 at jitter 1 without
  loss (500 rows each), and every loss-free run converged with 36 of 36 writes.
  Every arm of both plans runs as EXP-0024's until the first election (nothing
  before it carries two records), so a first leader after t=60 cannot occur in
  a loss-free run.
- Development runs of both plans on seeds 1–100, by the planner, the plan's
  auditor, and the builder: 0 violations in 6000 runs; the control and HB1 held
  there; HA4's count was 86 and HB5's 99 of 100; HA5's ratios were 0.45, 0.59,
  and 0.53; HB6 held in 100 of 100 pairs at each jitter (+2 to +4 at jitter 0,
  +1 to +12 at jitter 1); every exact claim held. A sweep of every demo under
  chunks, the anchor, and bandwidth: no violation beyond the drift-lease demos'
  designed stale reads (identical in every arm). The auditor also ran a search
  of random fault stories with a per-tick comparison of servers' states.
- HB6 at neighbouring timings (the auditor's development runs, seeds 1–100):
  at timeouts 19–39, 21–41, 20–39, 20–41, 18–38, 22–42, and 24–48 with
  heartbeat 8, and 20–40 with heartbeat 9, between 1 and 7 of the 100 jitter-1
  pairs per timing were not slower with bandwidth 2 (25 of 800); with
  heartbeat 7, 4 at jitter 1 and 18 of 100 even at jitter 0. The every-pair
  claim is therefore made at jitter 0 only, and the jitter-1 claim is a count.

None of these used seeds 101–200.

## Method and controls

- **Plans:** [exp-0038-anchor.plan](data/exp-0038-anchor.plan) and
  [exp-0038-sizes.plan](data/exp-0038-sizes.plan); 3000 runs each, seeds
  101–200.
- **Commands**, from a clean worktree at the pre-registration commit:

  ```sh
  java tools/Chronos.java build
  java -jar build/chronos.jar report docs/06-experiments/data/exp-0038-anchor.plan OUT
  java -jar build/chronos.jar report docs/06-experiments/data/exp-0038-sizes.plan OUT
  ```
  The CSVs are copied into `docs/06-experiments/data/` and committed separately;
  the charts are not committed.
- **HA1's check, before any hypothesis is read** (D = `docs/06-experiments/data`):

  ```sh
  for T in runs summary timeline timeline-summary series; do
    N=$(tail -n +2 D/exp-0024-$T.csv | wc -l)
    diff <(tail -n +2 D/exp-0024-$T.csv) <(tail -n +2 OUT/exp-0038-anchor-$T.csv | head -n "$N")
  done
  ```
  N is 1501, 16, 1501, 16, and 681; every diff must be empty.
- **Pairing** uses the run table's identity columns. HB1 joins
  `exp-0038-sizes-runs.csv` (scenario `catch-up`, bandwidth 0) with
  `exp-0024-runs.csv` on threshold, jitter, loss, and seed, and compares the
  columns both have.
- **`catch_up_ticks`' target is each run's own:** the highest index any server
  had applied when C recovered. Paired arms can have different targets at
  jitter 1, where a live follower one reply behind installs a snapshot in one
  arm and not the other, which shifts the leader's applies (in development, 5
  of 100 `catch-up` and 2 of 100 `catch-up-wide` pairs of HB5 at jitter 1).
  HB6's pairs differ before the recovery in the messages to C, which carry
  several entries and arrive later at bandwidth 2, and rarely in an early
  two-entry message among the live servers (4 of 400 development pairs); a
  message of one record takes no extra tick at bandwidth 2, so the leader's
  applies near the recovery, and the targets, agree (400 of 400 in
  development).
- **Missing values:** `catch_up_ticks` is empty in a run where C crashed again
  or had not caught up when the run ended; the summary averages the runs that
  have it, and its `catch_up_ticks_n` column says how many. The results must
  give that count wherever they give the mean.
- **The run:** the plans and these hypotheses are committed and pushed before the
  first held-out run.

## Results

Run on 2026-10-28 from a clean worktree at the pre-registration commit
`79c874c` (pushed before the run), with Eclipse Temurin `25.0.4.1+1-LTS` on Linux
6.18, source digest `901c43c8…`. 6000 runs; datasets committed as `8422374`
(each plan's run, summary, timeline, timeline-summary, and series tables, for
example [the anchor plan's runs](data/exp-0038-anchor-runs.csv) and
[the sizes plan's runs](data/exp-0038-sizes-runs.csv)). HA1's five diffs were
run first and were empty. The hypotheses were then read with a scratch script
that applies each one as written. No `catch_up_ticks` value is missing in any
run of the sizes plan, lossy runs included (`catch_up_ticks_n` is 100 in every
summary row).

| Hypothesis | Verdict | What the data show |
|---|---|---|
| HA0 | Supported | 0 violations in 3000 runs |
| HA1 | Supported | All five diffs empty: the anchor plan's run and timeline tables (1500 rows each), summary and timeline summary (15 rows each), and series (680 rows) begin with EXP-0024's |
| HA2 | Supported | At jitter 0 all 400 pairs at `T` = 0, 8, 16, and 32 are identical |
| HA3 | Supported | All 1000 loss-free anchored runs: no install at `T` = 0 and 32, one at 8 and 16, one or two at 4 (81 and 19 runs at jitter 0, 97 and 3 at jitter 1); all converged with 36 of 36 writes |
| HA4 | Supported | No loss-free pair has more installs anchored (1000 pairs); at `T` = 4, jitter 0, 81 of 100 anchored runs installed once (the plain arm: 13) |
| HA5 | Supported | At jitter 1 and 100‰ the anchored arm installed 136 of the plain arm's 284 (47.9%), 115 of 192 (59.9%), and 50 of 73 (68.5%) at `T` = 4, 8, and 16 |
| HB0 | Supported | 0 violations in 3000 runs |
| HB1 | Supported | All 600 `catch-up` rows at bandwidth 0 equal EXP-0024's rows on the 33 columns the tables share |
| HB2 | Supported | All 600 `catch-up-wide` rows at bandwidth 0 equal their `catch-up` pair but for `scenario`, `records_sent`, and `snapshot_records` |
| HB3 | Supported | Without loss `T` = 8 carried fewer records than `T` = 0 in all 400 `catch-up` pairs, and more in all 200 `catch-up-wide` pairs at jitter 0 (by 29 to 65 records) |
| HB4 | Supported | Without loss chunks of 4 carried fewer records than the whole snapshot in all 400 pairs |
| HB5 | Supported | Without loss chunks were slower in every pair at jitter 0 (exactly 4 ticks in all 100 `catch-up` pairs; 29 to 37 in `catch-up-wide`), in all 100 `catch-up-wide` pairs at jitter 1 (29 to 43), and in 100 of 100 `catch-up` pairs at jitter 1 (4 to 9; at least 90 required) |
| HB6 | Supported | At `T` = 0 without loss bandwidth 2 was slower in all 100 `catch-up` pairs at jitter 0 (2 ticks in 58, 3 in 8, 4 in 34) and in 94 of 100 at jitter 1 (at least 85 required; 6 pairs were faster by 2 to 4 ticks) |
| HB7 | Supported | All 2000 loss-free runs converged, completed 36 of 36 writes, and had one leader term |

**Exploratory, with no prediction:**
- **Which installs the anchor spared:** without loss at jitter 1 the plain arm
  installed 232, 148, 132, and 20 snapshots at `T` = 4, 8, 16, and 32, the
  anchored arm 103, 100, 100, and 0: exactly one per run at 8 and 16, which
  HA3's design takes to be the recovered server's. The tables do not name the
  installing server, so that the spared installs were the live followers' is
  inferred from these counts, not observed.
- **What the anchor sends instead:** mean `entries_sent` at jitter 1 without
  loss rose from 286.4 to 288.1 at `T` = 4 and moved by at most 0.1 at the
  other thresholds; snapshots sent fell from 5397 to 5032, 4389 to 4341, 2566
  to 2534, and 20 to 0 (the leader resends a snapshot with each heartbeat to
  a server that does not answer, the crashed one included, so sends far exceed
  installs).
- **Part A under loss:** 24 to 26 of 100 runs converged in every arm, the same
  in both arms but at `T` = 8 (24 against 25); at `T` = 32 the anchored arm
  installed 1 snapshot against 2.
- **The wide state at jitter 1, whole against entries:** the whole snapshot
  carried more records in 95 of 100 pairs at bandwidth 0 (means 939.5 against
  903.5) and 88 at bandwidth 2 (955.3 against 923.4); catching up took as long
  at bandwidth 0 (7.13 ticks, n = 100 each) and less with the snapshot at
  bandwidth 2 (9.68 against 11.12, n = 100 each).
- **Part B under loss:** 21 to 26 of 100 runs converged per arm (EXP-0024:
  about a quarter); mean `catch_up_ticks` (n = 100 in every arm) ranged from
  5.62 (entries, no bandwidth) to 16.93 for chunks of the small state and 28.05
  for chunks of the wide one (at most 90 ticks).
- **`applied_spread`:** in every loss-free arm at jitter 0 the mean spread
  peaked at the t=300 sample, between 21.00 (bandwidth 2, whole) and 27.00
  (chunks of the small state), except the wide state in chunks (29.00 at t=320),
  and was 0 from the t=410 sample on.

**What this does not show.** Records, not bytes; links that do not queue, so
no heartbeat waits behind a large message; one bandwidth on every link, one
chunk size, one cluster shape and timing; which server installed is not in the
tables; finite seeded runs, not a proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-27 | — | Planned; hypotheses committed before the first run |
| 2026-10-28 | `fed58d4` | Pre-registered: the record with the build audit's correction to the method, and the two plans, pushed before any run on seeds 101–200 |
| 2026-10-28 | `79c874c` | Run on seeds 101–200 from the pre-registration commit (datasets `8422374`): HA0–HA5 and HB0–HB7 supported |

[EXP-0024](EXP-0024-snapshots-catch-up.md) ·
[ADR-0034](../05-decisions/0034-message-sizes-and-chunked-snapshots.md) ·
[Experiments](index.md)
