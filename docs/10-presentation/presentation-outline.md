---
title: "University presentation outline"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-11-17
tags: [chronos]
---

# University presentation outline

A draft deck for about 20 minutes plus questions: one heading per slide, what the
slide shows, and speaker notes. The main deck (slides 1–19) tells one story in
five results; the backup slides after it keep every other result, for questions
([ADR-0040](../05-decisions/0040-ready-to-defend.md)). The draft is for the student to rehearse,
reword, and cut. It is not evidence of understanding, and the course's own rules
(length, AI disclosure, required sections) override it.

Every figure comes from a command in [figures](figures.md). Every number names
its source, so it can be refreshed from the latest `verify` output and
experiment records. The [live-demo plan](live-demo.md) and
[rehearsal checklist](rehearsal-checklist.md) go with this outline.

## 1. Chronos: a deterministic laboratory for distributed systems

**Shows:** title, name, course, the date, and "pure Java 25, JDK only".

**Notes:**
- One sentence: a single-process simulator for watching Raft under crashes,
  partitions, and message loss, where every run can be repeated exactly.

## 2. Why simulate?

**Shows:** a bug that appears only when a message arrives late, and the question:
can concurrent-looking behavior be made reproducible and explainable?

**Notes:**
- Real clusters run on real clocks and threads, so the same test can pass or fail
  depending on timing.
- The goal is not speed. It is runs you can repeat, inspect, and argue about.

## 3. The core idea: one event loop, logical time

**Shows:** the three-line `ordering` demo, with the hand prediction first.

**Notes:**
- Time is ticks, not seconds. Events run in `(time, insertion sequence)` order,
  so ties are broken by the order of scheduling, never by chance.
- Randomness is seeded and keyed (SplitMix64, one stream per consumer), so a
  seed fixes the whole run.
- Rule: no wall clock, no sleeps, no threads, and no hash-ordered iteration in
  the simulation packages.

## 4. Architecture and enforced boundaries

**Shows:** the package diagram from [architecture](../09-diagrams/architecture.md):
`core → simulation → network → consensus → experiment / visualization`, with
`ui` and `chart` as the only Swing/AWT packages.

**Notes:**
- `check-architecture` fails the build if a deterministic package imports AWT,
  I/O, threads, or a higher package. Show one rule in `tools/Chronos.java`.
- The window sees only a read model (`visualization`), never a `RaftNode`.

## 5. Object-oriented design choices

**Shows:** four small code excerpts: a value record (`SimTime`), the sealed
`TraceEvent`, composition (`SimulatedNetwork` has a scheduler), and the
`Scenario` interface where it is consumed.

**Notes:**
- Immutable records for values, encapsulated mutable state where needed.
- Polymorphism without a class tree: sealed interfaces and pattern matching
  (`RunMetrics` switches over trace events), and enums with behavior (`Metric`).
- Composition over inheritance: `LabPanel` owns Swing components and extends
  none.
- Prepare the "why not inheritance?" answer from
  [design decisions](../03-java-oop/design-decisions.md).

## 6. The virtual network

**Shows:** a few lines of the `flood` trace and the fault list: crash, recover,
partition, heal, loss, jitter.

**Notes:**
- Latency is at least one tick. Messages to a crashed node, or across a
  partition at delivery time, are dropped and traced.
- Each link draws from its own seeded stream, so changing one link's traffic
  does not shift another link's randomness.
- Since v1.13 each node has its own clock, which can drift; since v1.23
  messages have sizes and links a bandwidth; since v1.24 servers can sit in
  regions, with longer links between them; since v1.27 each server can have a
  disk that syncs late.

## 7. Raft in Chronos

**Shows:** roles and terms, AppendEntries with the consistency check, the commit
rule (current term only, hence the no-op), and the monitors' list.

**Notes:**
- Implemented: elections, heartbeats, log replication, commitment, apply,
  durable versus volatile state on crash and recovery.
- Opt-in, each with its ADR and an experiment:
  - PreVote and CheckQuorum (Ongaro §9.6, §6.2);
  - client sessions for exactly once;
  - reads at the leader by ReadIndex or under a lease, at followers, or
    serializable at a near server;
  - leadership transfer, to a named or a chosen target;
  - snapshots, sent in chunks;
  - membership changes, one server at a time or by joint consensus;
  - session expiry and a bound on open sessions;
  - FIFO client order;
  - disks that sync late.

  The [status](../01-project/status.md) lists them all.
- With every option off, the runs behind every committed dataset are unchanged
  by later milestones: each gate regenerates them byte for byte. The golden
  traces changed only where a milestone changed what a run prints.
- The monitors check, on every trace, election safety, log matching, leader
  completeness, state-machine safety, and the rules for reads, sessions,
  transfers, and membership. They can find counterexamples; they do not prove
  correctness.

## 8. Live demo: a partition

**Shows:** the [live-demo plan](live-demo.md), steps 1–5: the laboratory, a
partition with a leader on the small side, then the heal.

**Notes:**
- Predict before clicking: the two-node side cannot commit, because it lacks a
  majority.
- If the window fails, switch to the pre-rendered figures (slide 9) without
  apologizing at length.

## 9. What the laboratory shows

**Shows:** `elected.png`, `split.png`, and `healed.png` side by side
([figures](figures.md)).

**Notes:**
- `split.png` (t=160): n1 still leads term 1 with `a=1` uncommitted, and n4 leads
  term 2 with `b=2` committed. Two leaders, in different terms; this is allowed.
- `healed.png` (t=200): n1 stepped down, `a=1` was overwritten, and every log is
  `noop, noop, b=2`.
- Every click is recorded at a tick, so the session is a script that replays the
  same trace headlessly.
- Since v1.26 a time axis under the ring shows every server's status over the
  whole run, and a click on it moves the run to that tick (backup B25). Since
  v1.28 the window saves the run it holds as a file, and opens it again
  (slide 15).

## 10. From runs to experiments

**Shows:** a plan file ([exp-0011.plan](../06-experiments/data/exp-0011.plan)), the
pipeline plan → runs → metrics → CSV → summary → chart, and a provenance line.

**Notes:**
- A plan is scenarios × conditions × seeds. Each run is a fresh cluster.
- Metrics are computed from the typed trace, never by parsing text.
- Each result file starts with the commit and a SHA-256 of the sources, so the
  numbers are bound to the code that produced them.
- Since EXP-0023 (v1.8), each experiment's hypotheses are committed and pushed
  before one run on held-out seeds 101–200; development uses seeds 1–100.
  Earlier experiments, results 1–3 among them, fixed their hypotheses before a
  single run on seeds 1–20 or 1–30.

## 11. Result 1 of 5: no minority commit (EXP-0002)

**Shows:** the `accepted_not_applied` chart, plus the
[EXP-0002](../06-experiments/EXP-0002-majority-partition.md) summary: 80 runs and
0 violations.

**Notes:**
- In the minority-leader runs, exactly one accepted entry was never applied (the
  cut-off leader's `a=1`). In the majority-leader runs, none was.
- The runner rerun matched the earlier hand-counted shell sweep on every count.
- Finding: a healed minority with a higher term deposes a working leader. That
  is correct Raft without PreVote, at a cost in availability.

## 12. Result 2 of 5: PreVote before and after (EXP-0013, EXP-0014)

**Shows:** the `leader_terms` charts of
[EXP-0013](../06-experiments/EXP-0013-prevote-partition.md) and
[EXP-0014](../06-experiments/EXP-0014-prevote-loss.md), and two lines of the
`partition majority-leader prevote=on` trace (t=110 and t=177).

**Notes:**
- **Source:** the rule comes from Ongaro's dissertation, section 9.6. A node
  asks "would you vote for me?" before raising its term. Voters say no while
  they still hear a leader, and asking changes nothing.
- **Results:** with PreVote, the leader elected before the partition was the
  only leader in 40 of 40 runs, against 0 of 40 without. Under 30% message loss,
  no leader was ever deposed (3.9 leader terms on average without PreVote).
- **Cost:**
  - exactly 4 more ticks before the first leader without loss (one round trip);
  - more split elections when only three nodes can vote (7 of 40 runs
    leaderless when a command arrived, against 4).
- **Honesty:** the hypotheses were committed first. One aborted attempt and its
  fix are in the record.

## 13. Result 3 of 5: stale reads and ReadIndex (EXP-0022)

**Shows:** the `stale_reads` bar chart of
[EXP-0022](../06-experiments/EXP-0022-stale-reads.md), and the
`stale-read local` trace around t=133–138.

**Notes:**
- **New in v1.7:** clients read as well as write. A leader cut off with a
  reader, after the majority elected a new leader and committed `x=2`, answers
  `x=1`: the stale read of Ongaro's §6.4.
- **ReadIndex** answers only after a majority has confirmed, after the read
  arrived, that nobody replaced the leader. No stale read in 480 runs; the
  price is waiting (about 150 ticks here, for the heal).
- **CheckQuorum** also prevented every stale read, but by timing: the old
  leader stepped down before the read arrived, once by a single tick.
- **Honest result:** one prediction failed in 1 of 120 runs, on the scenario's
  deadline, the same lesson as EXP-0020.

## 14. Result 4 of 5: persist before you answer (EXP-0042)

**Shows:** the `lost_commits` and `split_terms` charts of `exp-0042-power` at
disk 4, persisting first and answering early
([EXP-0042](../06-experiments/EXP-0042-disks-and-lost-writes.md)), and the third
write in `power-loss writes`, run with and without `persist=later`.

**Notes:**
- **New in v1.27:** a server's writes reach its disk only at a sync, `disk`
  ticks after its first unsynced write. A crash loses what was not synced, or
  keeps a drawn prefix of it (`torn=on`). The rule from Ongaro's Figure 3.1
  and §10.2.1: persist before you answer
  ([ADR-0038](../05-decisions/0038-disks-and-lost-writes.md)).
- **Result (seeds 101–200, 9000 runs):** persisting first, no violation in
  4 200 runs. Answering early, after every server lost power at once, at jitter
  0 and disks 2, 4, and 8:
  - a committed write was lost in 0, 66, and 100 runs of 100 (the writes
    scenario, without torn writes);
  - a term had two leaders in 0, 57, and 99 (the election scenario, without
    torn writes; torn writes lost less).

  Every one of them came after lost writes.
- **Cost:** persisting first, each write cost two syncs (`2·disk` ticks),
  exactly in 468 of the 600 runs at jitter 0 (no loss) and more in 130.
- **Honest result:** one prediction failed. In one seed at disk 4, the client
  finished 3 ticks under the registered bound, because group commit let a write
  share a sync already pending (H5 not supported); the record says why.

## 15. Result 5 of 5: every run replays from its file (EXP-0043)

**Shows:** `src/test/fixtures/replicate-seed2.run` (25 lines: the setup, every
call the driver made, the end, the draws, the trace's SHA-256, and the file's
own SHA-256), the output of `replay` on it, and the measures of
[EXP-0043](../06-experiments/EXP-0043-replayable-runs.md).

**Notes:**
- **New in v1.28:** a run is written as its inputs, not its events: how the
  cluster was built, and every call its driver made, in order. A replay builds
  the cluster again and makes the same calls. Determinism (slide 3) is why the
  trace comes out byte for byte
  ([ADR-0039](../05-decisions/0039-replayable-runs-from-files.md)).
- **Result (every committed plan, 98 730 runs, 91 200 on seeds 101–200):**
  - every run replayed to its trace and metrics;
  - all 789 840 one-byte corruptions were refused;
  - files written in two JVMs with different locales and time zones were
    identical;
  - every replayed run table equalled the committed one.
- **Why the order of calls is in the file:** replaying each control at its own
  tick instead changed the run in 90.7 % of the runs where a control was given
  ahead of its tick, and in none of the others, as derived before the run.
- **Limits:** replay is promised on the build that wrote the file, and the
  file's SHA-256 catches accidents, not a forger.

## 16. How it is verified

**Shows:** the `verify` output (788 tests, the architecture and vault checks,
the packaged runs against their fixtures) and the probe totals from
[verification](../01-project/verification.md).

**Notes:**
- Golden masters show that the same inputs give the same trace. Mutation probes
  show that the tests notice injected defects: the v1.28 probe ran 1 852
  mutants, every earlier milestone's included, after a no-op control.
- Every experiment's hypotheses were fixed before its run (since v1.8,
  committed and pushed before one run on held-out seeds), and every committed
  dataset is regenerated byte for byte at each milestone's gate.
- None of this proves Raft correct for all executions. Finite seeded runs are
  evidence, not proof.
- Hosted CI is blocked by billing, so the runs are local, in a cloud session,
  and recorded with revision and JDK.

## 17. Limits and future work

**Shows:** a short list:
- ticks are not seconds, and records are not bytes;
- loss is independent per message, and links do not queue;
- in Raft runs, latency is one value or two by region, the same both ways
  (plus seeded jitter); the network itself allows any one-way latency per link;
- one disk delay, the same for every server; no server can tell it lost data,
  and none recovers specially;
- replay is promised only on the build that wrote the file (another build
  reports a match or a mismatch);
- the window has run only under Xvfb, never on a real display;
- finite seeded runs are evidence, not proofs.

**Notes:**
- Name the next experiment you would run, and what would falsify it: for
  example, a server rejoining after it lost its disk (left for later in
  [ADR-0038](../05-decisions/0038-disks-and-lost-writes.md)), or replay across
  builds as a regression check.

## 18. AI assistance and my role

**Shows:** the disclosure the course requires.

**Notes:**
- **What the record shows:** the code, tests, experiments, and this vault were
  written with Claude Code, an AI assistant, working from the owner's
  instructions. Since v1.16, separate AI agents planned, audited, built, and
  audited each milestone, and the lead integrated their work. Almost every
  commit names the AI as co-author, and each milestone's journal records what
  the AI did.
- **Your part, in your own words:** which decisions you made, which parts you
  can explain without notes (the
  [core study path](../03-java-oop/core-study-path.md) is a checklist), and how
  you checked the work. The vault does not claim this for you.
- Confirm the course's rules on AI assistance before presenting.
- Do not present generated text as proof of understanding.

## 19. Questions

**Shows:** the repository and the vault's start page.

**Notes:**
- Practice with the [defense questions](defense-questions.md) and the
  [core study path](../03-java-oop/core-study-path.md).
- The backup slides below answer "what about…?" questions on every other
  experiment.

## Backup slides

Every other result, kept from earlier drafts with its numbers as recorded, in
the order of the experiments. Each points to its record; check a number there
before using it.

### B1. Loss and elections (EXP-0011)

**Shows:** the `first_leader_tick` and `leader_terms` charts
([EXP-0011](../06-experiments/EXP-0011-loss-and-elections.md)).

**Notes:**
- The hypotheses were committed before the run, and all four held.
- From 0‰ to 300‰ loss, the mean first leader moved from tick 27.1 to 49.2,
  and leader terms went from exactly 1 to 3.9 on average. Lost heartbeats alone
  depose leaders.
- Caveat: `converged` is a snapshot at the horizon. The 12 non-converged runs
  were all mid-election in their last 25 ticks.

### B2. CheckQuorum (EXP-0015, EXP-0016)

**Shows:**
- the `accepted_not_applied` and `leader_terms` charts of
  [EXP-0015](../06-experiments/EXP-0015-checkquorum-stale-leader.md);
- the `leader_terms` chart of
  [EXP-0016](../06-experiments/EXP-0016-checkquorum-loss.md);
- two lines of the `stale-leader prevote=on checkquorum=on` trace (t=111 and
  t=120).

**Notes:**
- **Source:** Ongaro's dissertation, section 6.2. A leader steps down when a
  whole election timeout passes without replies from a majority. The mechanism
  follows the etcd library: one check per 20-tick window.
- **Benefit:** a leader cut off alone lost all 8 of its client's commands
  without CheckQuorum. With it, it lost 1 to 3 and refused the rest. The bound of
  three was derived from the rule before the run.
- **Interaction:**
  - CheckQuorum alone made the cut-off node stand for higher terms and depose
    the other side at the heal (2.7 leader terms against 2.0);
  - with PreVote as well it did not, except in one pair, which is reported as
    a failed hypothesis.
- **Cost:** none up to 10% message loss. At 30%, 12 of 30 runs had a working
  leader step down although nothing had failed.

### B3. Over time (EXP-0017, EXP-0018)

**Shows:** the `leaders` line chart of
[EXP-0017](../06-experiments/EXP-0017-stale-leader-time.md) without loss, and the
`available` line chart of
[EXP-0018](../06-experiments/EXP-0018-availability-under-loss.md) at 300‰.

**Notes:**
- **New measurement:** each run's trace, replayed tick by tick. At every tick:
  is there a leader that could commit, and does anyone still believe it leads
  without being able to?
- **Stale leader:** it lasts 90 to 99 ticks without CheckQuorum and about 30
  with it. With PreVote, CheckQuorum adds no tick without a leader.
- **Availability under loss:** at 30% loss, an unprotected cluster has no
  leader able to commit for about 58 ticks per run. With PreVote it never
  lacks one after the first election.
- **An old question answered:** EXP-0011's non-converged runs were still
  settling when the run ended. A manual analysis is now a table lookup.

### B4. Heartbeat and cluster size (EXP-0019)

**Shows:** the `available` line charts of
[EXP-0019](../06-experiments/EXP-0019-timing-and-size.md) at 300‰ for
heartbeat 4 and heartbeat 12 (five nodes), side by side.

**Notes:**
- **New in v1.4:** a plan can name clusters (size, timeouts, heartbeat). The
  same four arms ran on five clusters, 1800 runs in about 4 seconds.
- **The earlier results depend on the heartbeat.** At heartbeat 4 (five
  heartbeats per minimum timeout) even the unprotected cluster rarely loses a
  leader: 2.4 ticks without one at 30% loss. At heartbeat 12, PreVote alone
  lost a leader in 4 of 30 runs.
- **CheckQuorum's cost** with PreVote at 30% loss: 0, 23, and 96 ticks without
  a leader at heartbeat 4, 8, and 12. At 12 it takes back most of what
  PreVote gave.
- **Cluster size cuts both ways:** seven nodes lose more leaders without
  options (more followers to time out); three nodes pay more for CheckQuorum
  (a leader needs its only two peers' replies). The second difference was
  small and is reported as narrow.

### B5. Retries and exactly-once (EXP-0020)

**Shows:** the `client_duplicates` bar chart of
[EXP-0020](../06-experiments/EXP-0020-client-retries.md), and the
`client exactly-once` trace around t=58–111.

**Notes:**
- **New in v1.5:** a client on its own node, which can lose answers. A leader
  that commits a command and crashes before answering leaves the client in the
  dark, so the client retries.
- **The problem:** retrying with a new sequence number ran 149 commands a
  second time in 120 runs. Not retrying lost commands instead.
- **The fix (Ongaro 2014, section 6.3):** each server remembers, per client,
  which sequence numbers it executed, and ignores a repeat. With the same
  number on every retry: no duplicate in 240 runs, and exactly the same
  messages as the naive client.
- **Honest result:** two of the six predictions failed under loss, because the
  scenario's crash did not always happen. The record says why.

### B6. The window against the ratios (EXP-0021)

**Shows:** the `leader_terms` bar charts of
[EXP-0021](../06-experiments/EXP-0021-window-and-ratios.md) for cluster C
(timeouts 20–40, heartbeat 8, latency 2) and cluster D (every length doubled,
run twice as long), side by side; then cluster W (40–80, heartbeat 8).

**Notes:**
- **New in v1.6:** a cluster line can set the link latency, so an experiment
  can double every length at once.
- **Ticks are only a unit.** Doubling the timeouts, heartbeat, latency, and run
  length changed no mean beyond its pre-registered tolerance (12 of 12
  comparisons). What matters are ratios: heartbeats per timeout, and latency
  per timeout.
- **EXP-0019's heartbeat effect is a ratio effect.** A 40-tick window at
  heartbeat 8 (five heartbeats per timeout) behaved like heartbeat 4 with a
  20-tick window: about one leader per run, and CheckQuorum free.
- **Latency costs time, not leaders.** Doubling the latency alone delayed the
  first leader by 7 to 23 ticks and lengthened outages, but did not change how
  often CheckQuorum stepped down: a leader counts replies per window, and
  latency only shifts them.

### B7. Leadership transfer (EXP-0023)

**Shows:** the `transfers_completed` bar chart of
[EXP-0023](../06-experiments/EXP-0023-leadership-transfer.md), and the
`handover transfer` trace from t=120 to t=126.

**Notes:**
- **New in v1.8:** a leader that must go down hands over first (Ongaro §3.10).
  It stops taking client requests, catches the target up, and sends one
  `TimeoutNow`; the target stands at once, without a pre-vote.
- **The saving:** without loss a transfer left the cluster without an available
  leader for 4–6 ticks, a crash for 19–95, in all 800 pairs.
- **When it fails:** a lost `TimeoutNow` means an abort after the minimum
  timeout; at 100‰ about one transfer in seven did not complete. A transfer to
  a server that is already down always aborts, and then costs more than a crash.
- **Honest result:** the dissertation never evaluated the extension, so there
  are no published numbers to compare with; the first expectation for a lost
  target was wrong, and a hand-checked trace showed why.

### B8. Snapshots for a server far behind (EXP-0024)

**Shows:** the `catch-up snapshot=8` trace at t=301 (the install) and its
summary line, and the table of entries carried per threshold from
[EXP-0024](../06-experiments/EXP-0024-snapshots-catch-up.md) (the charts are
one per threshold, so the table compares them).

**Notes:**
- **New in v1.9:** with `snapshot=N` each server replaces its applied entries
  with a snapshot of the key-value state and the client sessions (Ongaro,
  chapter 5). A server too far behind gets the snapshot instead of the entries.
- **The saving:** without loss compaction cut the entries the leader sent to
  29–57%, mostly entries sent to the crashed server, and every log stayed
  under the threshold.
- **Exactly as predicted:** a threshold the run never reached before the
  recovery changed nothing on the wire; a threshold of 4 made the recovered
  server install twice, because the leader compacted again while it caught up.
- **Honest limits:** messages have no sizes here (sizes and chunks since
  v1.23, backup B22), so a snapshot costs what a heartbeat does; with jitter a follower one reply behind was sometimes sent a
  snapshot it did not need.

### B9. Membership changes (EXP-0025)

**Shows:** the `membership remove` summary line beside `membership remove
leasevote=on`, and the table of additions committed per latency from
[EXP-0025](../06-experiments/EXP-0025-membership-changes.md).

**Notes:**
- **New in v1.10:** a leader adds or removes one server at a time through a
  configuration entry in the log, used as soon as it is appended (Ongaro,
  chapter 4). A new server is caught up first, in rounds that must each end
  within the minimum election timeout. A leader waits for an entry of its own
  term to commit before changing the membership (Ongaro's 2015 correction).
- **A removed server left running:** it never learns of its removal, so it
  keeps standing. Without protection it deposed 4–7 leaders per run. The vote
  lease kept one leader in every loss-free run; PreVote kept every term.
- **Exactly as predicted:** additions committed in 4×latency ticks up to
  latency 9, and never at 10 or 12, against a minimum timeout of 20.
- **Honest limits:** one server at a time, no joint consensus (since v1.21,
  backup B20), and the same latency on every link (regions since v1.24, backup
  B23).

### B10. Writes in flight and follower reads (EXP-0026)

**Shows:** the `pipeline 1` and `pipeline 8` summary lines, n1's log from
`pipeline 4 seed=5 jitter=2` (`x=3, x=1, x=4, x=2, …`), and the reads table
from [EXP-0026](../06-experiments/EXP-0026-pipelining-and-follower-reads.md).

**Notes:**
- **New in v1.11:** a client keeps a window of operations in flight, and
  sends with each write the lowest one still without a success, its floor.
  Servers forget the numbers below it (Ongaro, §6.3). A follower asks the
  leader for a read index and answers from its own state once it has applied
  it (§6.4).
- **Throughput, not order:** eight writes in flight finished 2.9 times sooner
  than one, but with jitter every run with four or more in flight executed
  some out of order. Raft does not promise a client's order (§11.1.2).
- **Exactly as predicted:** at jitter 0 the read ticks took only the values
  the leader's identity allows, 288 or 336 at the leader and 496 or 600 at
  followers.
- **The trade:** a follower read took about 1.7 times as long, and the
  busiest server handled 42% fewer messages (28% with jitter).
- **Honest limits:** the leader runs one probe round per query; no FIFO
  option (one since v1.17, backup B16); clients in fixed places.

### B11. What a session timeout keeps and costs (EXP-0027)

**Shows:** the `sessions stop` and `sessions reregister` summary lines, n1's
`SessionExpired` notes from `sessions stop`, and the table of means from
[EXP-0027](../06-experiments/EXP-0027-session-expiry.md).

**Notes:**
- **New in v1.12:** a client registers first, and its session is named by the
  index of its registration entry (Ongaro, Figure 6.1). With a timeout, the
  leader stamps each entry with its time, and every server expires idle
  sessions as it applies entries, by that time: all expire the same sessions
  at the same index (§6.3). Keep-alives keep a session.
- **Faults at fixed ticks:** the client is cut off from t=120 to t=220 in every
  run, whatever it has done by then, so every arm faces the same fault.
- **The trade:** without a timeout every session stays open; at 150 two; at 60
  one or two. A client cut off for longer than the timeout loses its commands
  if it stops, and may run one twice if it registers again: in 100, 41, and 48
  of 100 runs (jitter 0, 1, and loss).
- **Expired too soon:** a client keeping alive every 20 ticks lost its session
  in 19 of 100 lossy runs with a timeout of 60, and in none with 150.
- **One hypothesis failed:** "no duplicate in a stopping run" ignored the
  visitors, which register again; 2 of 900 runs had one.
- **Honest limits:** one logical clock; keep-alives are not retried (retried
  since v1.19, backup B18); one cut of 100 ticks.

### B12. What a lease buys, and when a slow clock breaks it (EXP-0028)

**Shows:** the `drift lease 1000` and `drift lease 100` summary lines, the
reader's answers from `drift lease 100`, and the table of runs with a stale
read by rate from [EXP-0028](../06-experiments/EXP-0028-lease-reads.md).

**Notes:**
- **New in v1.13:** each node reads its own clock, and a clock fault changes a
  node's rate. With a lease bound, a leader answers a read at once while it
  holds a lease: from the start of a round a majority echoed, for the minimum
  election timeout divided by the bound (Ongaro, §6.4.1, Figure 6.3). The
  vote lease or PreVote is required.
- **The fault:** at t=80 the leader is cut off with the reader, and its clock
  slows to a rate from 1000 down to 100; the cut heals at t=200.
- **Inside the bound, safe:** no stale lease read at 1000 or 950 in 600 runs,
  nor at 500. **Beyond it, stale:** at 250 in 29, 12, and 4 of 100 runs
  (jitter 0, jitter 1, loss); at 100 in 97, 95, and 52, up to eight reads a
  run.
- **ReadIndex:** never stale at any rate, but it waits out the cut: lease
  runs sent fewer messages in all 1500 pairs.
- **Honest limits:** one slow leader per run; a fast follower's clock is not
  measured (since v1.18, backup B17); the lease counts from a round's start; finite runs are evidence.

### B13. Available is not confirmed under loss (EXP-0029)

**Shows:** the `confirmed` and `available` line charts at 300‰ and the table
of means at 200 and 300‰ from
[EXP-0029](../06-experiments/EXP-0029-confirmed-under-loss.md).

**Notes:**
- **New in v1.14:** `confirmed`: the available leader has heard, within the
  minimum election timeout, from a majority of its membership (replies and
  granted votes in its term). `available` sees partitions only.
- **Up to 100‰ the two agree** in at least 99 of 100 runs per configuration.
- **PreVote hides loss from `available`:** no unavailable tick in any of 500
  PreVote runs, yet at 300‰ 85 of 100 runs had unconfirmed ticks, about 10 a
  run (the longest run: stretches of 4 to 12 ticks).
- **PreVote still helps:** 0.08 and 0.17 times the plain configuration's
  unconfirmed ticks at 200 and 300‰. CheckQuorum narrows the gap by stepping
  down.
- **Honest limits:** no client load (since v1.20, backup B19); one cluster and
  timing; the window is a choice.

### B14. A recorded membership change is literal (EXP-0030)

**Shows:** the window with a spare (dashed ring) and the members row, then the
`membership_changes` and `leader_terms` charts from
[EXP-0030](../06-experiments/EXP-0030-lab-membership-replay.md).

**Notes:**
- **New in v1.15:** spares in the laboratory, Add to cluster and Remove from
  cluster for the current leader, a members row, and a dashed ring for a
  server outside the leader's membership. Each change is recorded with the
  server it was handed to.
- **Replayed on 100 other seeds:** both changes applied only where n1 led
  first, in 22, 21, and 19 of 100 runs. Every other change was refused
  visibly; none was left half done.
- **EXP-0025 through the lab:** without the vote lease the removed server
  deposed the leader two or three times in every loss-free run with both
  changes; with it, one leader held.
- **Honest limits:** one pair of scripts, one recipient, one cluster;
  refusals traced in four runs.

### B15. One probe round for many reads (EXP-0031)

**Shows:** the `readers read-index` summary lines with and without
`batchreads=on` (`read-ticks=288 busiest=n1:976` against `read-ticks=332
busiest=n1:472`), and the six round start ticks, 47 to 67, from the golden
master. Then the `probe_rounds`, `busiest_messages`, and `read_ticks` charts
from
[EXP-0031](../06-experiments/EXP-0031-one-round-for-many-reads.md).

**Notes:**
- **New in v1.16:** with `batchreads=on` a leader keeps one probe round
  outstanding; reads it serves meanwhile wait and share the next round
  (Ongaro, §6.4: "a single round of heartbeats for any number of read-only
  queries"). Off by default, so every earlier run is unchanged.
- **The one rule that matters:** a waiting read never joins a round already
  sent. An echo of that round may answer a heartbeat sent before the read
  arrived; a unit test answers three reads at t=14 if the rule is broken.
- **Derived before any run:** at jitter 0, 36 rounds become 6, read ticks
  grow by exactly 44 (eleven reads wait 4 ticks), and the busiest server
  handles exactly 504 messages fewer.
- **Results (1200 held-out runs):** every seed gave the derived values at
  jitter 0, and the arms without batching reproduced EXP-0026 row for row. A
  batching leader handled fewer messages than follower reads (482.50 against
  569.14 on average) and answered sooner, in every loss-free pair. Under
  loss it still needed fewer rounds in every pair.
- **Honest limits:** one demo, one cluster; load counted in messages, not
  in what they cost; a read that arrives during a round waits up to one more
  round trip.

### B16. FIFO client order (EXP-0032)

**Shows:** the summary lines of `pipeline 4 seed=1 jitter=2` (`reordered=1`)
and `pipeline 4 fifo=on seed=1 jitter=2` (`held=5 reordered=0`), n4's
`RequestHeld` lines from that golden master, and the `held_writes` and
`client_finish` charts from
[EXP-0032](../06-experiments/EXP-0032-fifo-client-order.md).

**Notes:**
- **New in v1.17:** an exactly-once client may ask for FIFO order
  (`fifo=on`; Ongaro, §11.1.2). Each write names the one before it while that
  has no success, and a leader holds a write until it has that one, then
  appends the held writes behind it with one broadcast
  ([ADR-0028](../05-decisions/0028-fifo-client-order.md)).
- **Why it holds:** Log Matching puts the predecessor's entry before the
  write's in every log, or the predecessor ran before. The oldest write
  without a success names nobody, so it is never held.
- **The mechanism, derived before the run:** without loss and with one
  leader, a FIFO run holds a write exactly where its twin without FIFO order
  would have appended one before its predecessor, and is otherwise the same
  run. EXP-0032 confirmed it in every loss-free pair (0, 62, 100, and 100
  runs held at jitter 2, exactly EXP-0026's runs that reordered); no FIFO run
  reordered, and the price without loss was at most 8 ticks.
- **Honest limits:** a lost write holds the writes behind it until it is
  retried; reads are not ordered with writes (a client's reads follow what it
  has seen since v1.25, backup B24); across a session expiry a
  write may run again after later ones.

### B17. Clocks that drift on every server (EXP-0033)

**Shows:** the summary of [EXP-0033](../06-experiments/EXP-0033-clocks-continued.md).

**Notes:**
- 4 800 runs. Inside the lease bound, no stale read and no overlapping leases;
  drift alone, up to 900‰, broke no lease.
- The fastest clock won the first election in 43% and 64% of runs, at drift 300
  and 900.
- Fast followers broke the lease's promise once (with no read), and cost the
  next leader its lease.

### B18. Sessions, continued (EXP-0034)

**Shows:** the summary of [EXP-0034](../06-experiments/EXP-0034-sessions-continued.md).

**Notes:**
- 10 800 runs. Clients that keep a registration's number opened one session
  each.
- Retried keep-alives lost the steady client's session in 5, 28, and 4 runs,
  against 19, 39, and 28 without.
- One prediction failed: a late first election evicted a live client at a bound
  of 5 open sessions, without loss.

### B19. Three measures of availability (EXP-0035)

**Shows:** the `available`, `confirmed`, and `committing` line charts at
300‰ for the writer every 10 ticks, and a table of means at 300‰ from
[EXP-0035](../06-experiments/EXP-0035-commands-that-commit.md) (held-out seeds
101–200).

**Notes:**
- **New in v1.20:** `committing`: the available leader committed a client
  command of its own term within the minimum election timeout. Three
  measures, from weakest to strongest claim: a leader that could commit
  (`available`), one that heard from a majority lately (`confirmed`), one
  that did commit lately (`committing`)
  ([ADR-0031](../05-decisions/0031-commands-that-commit.md)).
- **Load is data:** a client handed a write every 10 (or 5) ticks, written
  as a lab script; without load `committing` is always 0.
- **Not a strict hierarchy:** a commit can outlast the replies it rested on,
  so a leader can be committing while unconfirmed for a few ticks (seed 45 at
  300‰, t=109).
- **The result (held-out seeds):** at 300‰ with a write every 10 ticks, the
  plain configuration had 23.54 unavailable, 24.14 unconfirmed, and 51.77
  stalled ticks a run; PreVote 0.00, 0.85, and 24.86.
- **Honest limits:** the client's retry rule shapes the load (some writes
  reach the leader through a refusal, some commit twice); one cluster, one
  timing, jitter 0, no drift.

### B20. Four steps or one joint change (EXP-0036)

**Shows:** the timeline of the two configuration entries in the golden master
`membership replace-joint` (C_old,new `n1,n2,n3->n1,n4,n5` appended at t=64
and committed at t=68, C_new appended at t=68 to n4 and n5 only, committed at
t=72), beside the four steps of `membership replace` (committed at 68, 76,
80, and 84), and the `membership_ticks` chart from
[EXP-0036](../06-experiments/EXP-0036-catch-up-ahead-and-joint-consensus.md)
on the held-out seeds.

**Notes:**
- **New in v1.21:** joint consensus as an input (`JointChange`; Ongaro,
  §4.3): every decision during C_old,new needs a majority of each half, and
  any leader whose latest configuration is a committed C_old,new appends
  C_new. Single-server changes stay the default, as the dissertation
  recommends ([ADR-0032](../05-decisions/0032-joint-consensus-and-catch-up-ahead.md)).
- **Derived before the run:** four steps take 12×latency (an addition 4L,
  a removal 2L) and one joint change 6×latency (catch-up, C_old,new, C_new):
  24 and 12 ticks at latency 2 in the golden masters.
- **Also new:** a leader can catch a server up ahead of its change
  (`CatchUp`), so the addition itself takes one round trip.
- **Result (seeds 101–200, 5200 runs):** at jitter 0 the steps took exactly
  12L and the joint change exactly 6L in all 400 runs; with jitter 1 the joint
  change was faster in all 199 seed pairs (13–17 against 27–32 ticks at
  latency 2). Ahead additions committed in 85 and 52 of 100 runs at latency 10
  and 12, where every plain addition aborted. No tick was unavailable without
  loss. One prediction failed: in one run of 400 the client's last write was
  answered after the run's end (H9).
- **Honest limits:** a joint change cannot be abandoned once C_old,new is
  appended; a catch-up ahead is forgotten when the leader changes; no
  laboratory control for either input.

### B21. A named target against a chosen one, with a server down (EXP-0037)

**Shows:** the golden masters `handover down-target` and `handover down-auto`
side by side (n2 down from t=120; at t=160 n1 named n2 and aborted at t=180,
24 unavailable ticks; asked to choose, n1 chose n3, which led at t=166, 4
unavailable ticks), and the `transfers_completed` chart of `exp-0037-down` from
[EXP-0037](../06-experiments/EXP-0037-automatic-transfer-target.md) on the
held-out seeds.

**Notes:**
- **New in v1.22:** a transfer whose target the leader chooses
  (`AutoTransfer`; Ongaro, §3.10's "available followers"): the member with the
  highest match index among those it heard from within the minimum election
  timeout, ties to the first after it, chosen once, then a named transfer
  ([ADR-0033](../05-decisions/0033-automatic-transfer-target.md)).
- **Derived before the run:** in EXP-0023's scenario at jitter 0 the choice is
  the named target (every follower tied); a server down for two election
  timeouts is passed over by a leader that has heard from its live members, so
  the chosen transfer completes where the named one aborts.
- **Result (seeds 101–200, 9600 runs):** without loss `down-target` aborted
  in all 800 runs and `down-auto` completed in all 800, unavailable for 4–6
  ticks against 20–110; at 100‰, 86–87 of 100 chosen transfers completed. In
  EXP-0023's own scenario the choice changed little: at jitter 0 without loss
  every follower was tied, and the leader chose the named target in all 400
  runs.
- **Honest limits:** the leader sees only the log and recent replies; a server
  that fails within a window of the request can still be chosen, and then the
  transfer aborts as a named one would.

### B22. A snapshot's size, its chunks, and the anchor (EXP-0038)

**Shows:** the golden masters `catch-up snapshot=4 anchor=on` (one install at
t=301 where the plain run installs twice) and `catch-up wide=on snapshot=8
chunk=4 bandwidth=2` (six chunks, the install at t=333), and the
`records_sent` and `catch_up_ticks` charts of `exp-0038-sizes` from
[EXP-0038](../06-experiments/EXP-0038-message-sizes-and-chunked-snapshots.md)
on the held-out seeds.

**Notes:**
- **New in v1.23:** messages sized in records, an optional bandwidth with no
  queue, snapshots in chunks (Figure 5.3), and an optional `AppendEntries`
  anchored at the snapshot for a follower one reply behind (§5.1)
  ([ADR-0034](../05-decisions/0034-message-sizes-and-chunked-snapshots.md)).
- **Derived before the run:** a snapshot of four keys is cheaper than the
  entries it replaces, one of a key per write is not; chunks carry fewer
  records but cost a round trip each after the recovery; the anchor changes
  nothing where no follower is one reply behind and never adds an install.
- **Result (seeds 101–200, 6000 runs):** at threshold 4 and jitter 0 the
  anchor left one install in 81 of 100 runs where the plain arm had one in 13,
  and it never added one; under loss it installed 48–69% as many; chunks of 4
  carried fewer records in all 400 pairs and cost exactly 4 ticks (one round
  trip) for the small state at jitter 0, 29–37 for the wide one; a bandwidth of
  2 slowed catching up from entries by 2–4 ticks at jitter 0.
- **Honest limits:** records, not bytes; links do not queue, so the model
  cannot show a heartbeat delayed behind a large message.

### B23. Servers in regions (EXP-0039)

**Shows:** the summary of [EXP-0039](../06-experiments/EXP-0039-servers-in-regions.md).

**Notes:**
- 6 000 runs. Follower reads were slower than reads at the leader in every
  loss-free pair with one leader term.
- A run's 36 serializable reads at the home server took 144 ticks in all (4
  each) at jitter 0, at every far latency, faster than any other read, and were
  stale in 39 to 73 runs of 100 per group.

### B24. Reads that follow what a client has seen (EXP-0040)

**Shows:** the summary of [EXP-0040](../06-experiments/EXP-0040-reads-that-follow-what-a-client-has-seen.md).

**Notes:**
- 9 900 runs. Without `seen`, a serializable read at the near server missed its
  client's own write in 81 to 100 runs of 100 per group; with it, never.
- The wait cost 7 to 15 ticks over 24 reads at jitter 0, still cheaper than any
  linearizable read.

### B25. The time axis (EXP-0041)

**Shows:** the summary of [EXP-0041](../06-experiments/EXP-0041-time-axis.md).

**Notes:**
- 2 800 runs. The axis gave every server the view's status and term at every
  tick (1 066 800 ticks).
- At 108 800 return points, going back showed the past as it was and led
  forward to the same run.

[Figures](figures.md) · [Live demo](live-demo.md) ·
[Rehearsal checklist](rehearsal-checklist.md) ·
[Defense questions](defense-questions.md) · [Core study path](../03-java-oop/core-study-path.md) ·
[Status](../01-project/status.md)
