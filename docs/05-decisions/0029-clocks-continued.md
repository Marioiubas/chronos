---
title: "ADR-0029 — Clocks, continued: seeded drift on every server's clock, fast followers, and where a lease starts (v1.18)"
type: adr
status: accepted
created: 2026-10-24
updated: 2026-10-24
tags: [chronos]
---

# ADR-0029 — Clocks, continued: seeded drift on every server's clock, fast followers, and where a lease starts (v1.18)

## Context

The first of eleven milestones the owner chose after v1.17 ("okay go ahead
with candidates 1-11 in order"): clocks, continued: seeded drift on every
clock, a fast follower's clock, and a lease counted from the first reply.

[ADR-0024](0024-lease-reads.md) gave every node its own clock, a fault that
changes one clock's rate at a fixed tick, and opt-in lease reads. It left three
things open:
- its alternatives: "Seeded drift for every clock (each rate drawn around 1000).
  Realistic, but a fast clock times out first and tends to lead, and a fast
  leader's lease ends early: the leaders that break the assumption would be
  rare and the effect blurred. [...] It can come later on top of item 1";
- [EXP-0028](../06-experiments/EXP-0028-lease-reads.md): "A fast follower's
  clock is the other way to break the bound, not measured here";
- its limits: "the lease starts at the round's start, not at the first reply,
  which is safe but shorter than it could be".

Ongaro's dissertation (the copy read for ADR-0016, PDF SHA-256 `c9b8a814…`):
- §6.4.1, p. 73: "Up until now, the approach to read-only queries presented has
  provided linearizability in an asynchronous model (where clocks, processors,
  and messages can all operate at arbitrary speeds)."
- Figure 6.3, p. 74: once the heartbeats are acknowledged by a majority of the
  cluster, "it would extends [sic] its lease to start + election timeout /
  clock drift bound, since the followers shouldn't time out before then."
- §6.4.1, p. 74: "The lease approach assumes a bound on clock drift across
  servers (over a given time period, no server's clock increases more than this
  bound times any other)."
- §9, pp. 137–138, among further questions: "How well does leader election work
  when servers experience severe clock drift?" and "we do not know how leader
  election will perform if different servers use different election timeout
  ranges (this is related to the clock drift question above)."
- §4.2.3 (ADR-0021's vote lease) and PreVote's rule (ADR-0012): a server that
  heard from a leader within the minimum election timeout grants neither a vote
  nor a pre-vote. That rule, counted in each follower's own clock from the
  moment it accepted the leader's message, is what a lease relies on.

Corrected just before this ADR: the plan audit found two schedules, with
exact clocks, in which ADR-0024's lease gave a stale read: under PreVote alone
a pre-vote granted before a follower echoed the leader's round became a vote
after it, and a follower that echoed, crashed, and recovered voted at once.
ADR-0024 items 3 and 7 now say that with a lease bound every server refuses a
`RequestVote` while it hears from a leader, whatever the vote rule, and that a
server that recovers counts its restart as contact. The claim in item 9 rests
on both.

Found while planning: the monitor dates a read's start by its client's own
reading (`QueryAnswered.invokedAt`, set from the client's clock), and an
acknowledgment by the trace's true time. A client clock that drifts makes the
comparison wrong: in a planning run that drifted the clients too (seed 98,
drift 200, jitter 1), the reader's clock at 1186 per thousand dated a read
handed at t=55 as 65, after `x=1` was acknowledged at t=64, and the monitor
reported a stale read that was not. ADR-0024's laboratory already refuses to
set a client's clock.

## Decision

### Seeded drift on every server's clock (network)

1. **A drift in the conditions.** `NetworkConditions` gains `maxDriftPerMille`,
   D, from 0 (the default) to 999. `NetworkConditions(seed, jitter, loss)` keeps
   its meaning with D = 0, and `isFixed()` still means "links make no draws".
2. **One rate per clock, drawn once.** `SimulatedNetwork.driftClocks(nodes)`,
   called once and before the start, gives each named node, in ascending order,
   a rate drawn uniformly from 1000 − D to 1000 + D per thousand from its own
   stream keyed by the seed, a new `CLOCK_DOMAIN` (3), and the node's number
   (ADR-0007). The rate holds for the whole run unless a clock fault changes it;
   a crash and a recovery keep it (ADR-0024, item 2).
   - A rate other than 1000 is traced at t=0, before anything else, as a clock
     change (`t=0 CLOCK n4 rate=1194`), and counted with the faults in the
     footer; the draws are counted in `draws=`; the header ends with `drift=D`
     when D > 0.
   - Without drift nothing is drawn or traced, so every earlier run, fixture,
     and dataset is unchanged.
3. **Servers only.** `RaftCluster` names its servers, members and spares, and
   never its clients: a client's clock stays exact because the monitor dates a
   read's start by it (Context).
4. **Plans, the command line, and the laboratory.**
   - A plan's `conditions` line may end with `drift=D`; either every
     conditions line names a drift or none does. When they do, every table has
     a `drift` column after `loss`; bar-chart labels add the drift and
     line-chart files end with `-dD`. A plan without it means what it meant
     before.
   - The Raft demos and `lab` take `drift=D`; `flood` refuses it (it has no
     clocks that matter). A lab script's header writes `drift=D` after `loss=`
     when D > 0. A `script:PATH` scenario takes each run's conditions, drift
     included, as it takes jitter and loss.

### A fast follower's clock (the drift demo)

5. **`clock=leader|followers`.** At the cut the drift demo changes the clock of
   the server cut off (`leader`, the default, as in ADR-0024) or of every other
   server (`followers`). Given twice, the last value wins, as for every option.
6. **The fault scales the clock it finds.** Each clock it names runs RATE/1000
   times as fast as before, rounded down and at least 1 per thousand. With exact
   clocks that is RATE itself, as before; under drift, RATE 1000 changes no
   clock. A RATE that a drawn rate could push beyond 4000 per thousand
   (RATE × (1000 + D) / 1000 > 4000) is refused: on the command line with the
   message and the usage, before anything runs; in a plan that pairs such a
   scenario with such a drift (only `followers-4000` with any drift), at its
   first such run, before any output is written.
7. **The catalog** adds `drift-MODE-followers-RATE` for both modes and the rates
   1100, 2000, and 4000, after the leader's rates, in the six configurations
   with a vote rule. The summary line adds `clock=followers` only for them.
   - Every follower, not one: in the demo each follower echoes the leader
     until the cut, so a new majority needs three of the four, all bound by
     the vote lease; one fast follower cannot elect anyone early.

### Where a lease starts

8. **Unchanged:** the lease runs from the start of the latest round a majority
   echoed (ADR-0024, item 5). A follower's promise starts when it accepts the
   round, at some moment the leader knows only to lie between the round's start
   and the echo's arrival. Any later start trusts a bound on message delay that
   the lease's assumption, a bound on clock drift, does not give.
   - "Counted from the first reply", read as from the arrival of the round's
     first echo, outlasts that follower's promise by the echo's delay minus the
     margin the bound leaves (2 ticks in the demos), and another follower's by
     more; read as a lease held once the first echo arrives, it needs no
     majority. Both are rejected.
   - ADR-0024's limit "safe but shorter than it could be" is corrected: the
     round's start is the latest safe start under that assumption.

### The bound, stated for every clock

9. **The lease's promise** (no other server leads while it holds) rests on
   ADR-0024's voters' rules as corrected (items 3 and 7), and needs, for every
   follower whose echo counted, that its clock runs at most B/1000 times as
   fast as the leader's over the lease, and at least 500/λ per thousand, λ
   being the shortest link latency (250 in the demos): a follower's reading is
   rounded down, so its promise can end one of its own ticks early, and below
   that rate one tick is longer than the two latencies a newer leader still
   needs. A slow leader and a fast follower break it alike. Under seeded drift
   the promise holds for every pair when D ≤ 1000 (B − 1000) / (B + 1000): 47
   for B = 1100, where every rate is at least 953.

### Checks and measurements

10. **`metrics clocks`:**
    - `lease_overlaps`: lease answers a leader sent after the trace had
      recorded another server leading a later term. The observer is the trace,
      which sees every server at once; the answering leader could not know;
    - `clock_spread`: the fastest server clock's rate over the slowest's, per
      thousand and rounded up, in force at the end of any tick (1000 with exact
      clocks): a bound B covered the run when it is at least this and no server
      clock ran below 500/λ per thousand (item 9);
    - `first_leader_rank`: 1 plus the servers whose clocks ran faster than the
      first leader's when it was first observed leading; missing without a
      leader.
    An overlap is not a violation: the monitor still reports a stale lease read
    as one, whatever made it stale.

### Demos, fixtures, and the experiment

11. Golden masters `drift lease 4000 clock=followers` and
    `drift lease 1000 drift=300` at seed 0, checked by hand, and a plan fixture
    with drift and `metrics clocks`.
12. **EXP-0033, pre-registered:** seeded drift (0, 47, 300, 900) on the drift
    demo without a fault and with the leader slowed to a quarter; fast
    followers (1100, 2000, 4000) under the vote lease and under PreVote.

## Alternatives

- **Drift every node, clients included.** Truer to "every clock", but the
  monitor would report reads stale that were not (Context). It would need each
  read's true start in its observation, which prints in every trace with reads.
- **A rate that changes at seeded ticks.** Closer to a real oscillator's wander,
  but it needs a horizon or an endless chain of events, and a clock that changes
  after an election is already ADR-0024's fault, which item 6 composes with
  drift.
- **Drift in the cluster line or as a scenario parameter.** Every catalog entry
  would have to pass it on; conditions reach every scenario unchanged.
- **The fault's rate as an absolute value under drift.** It would erase the
  drawn rate at the cut, and RATE 1000 would no longer mean "no fault".
- **One fast follower in the demo.** It cannot elect a leader before the others
  are free (item 7); its effect is on liveness, shown by a test instead.
- **An overlap as a violation.** It would change EXP-0028's committed
  `violations` column, and a read answered during an overlap is linearizable
  unless a newer write was acknowledged before it began.
- **Overlaps counted in ticks.** Truer to the promise, but the trace does not
  carry a lease's end; an observation for it would change every lease trace.
- **A lease from the first reply, or from `start + minimum delay`.** Longer,
  but each trusts message delays (item 8).

## Consequences

- `network`: `NetworkConditions.maxDriftPerMille`, `driftClocks`, the clock
  streams, the header field.
- `consensus`: `RaftCluster` drifts its servers' clocks; no protocol change.
- `experiment`: the conditions' drift and its column; the `CLOCKS` metric group.
- `app`, `visualization`: `drift=D`, `clock=followers`, the catalog names, the
  lab header and the walkthrough option.
- **Limits:**
  - clients' clocks stay exact;
  - a rate is drawn once per run, uniformly, with no wander and no pause;
  - the demo has one fault time, the cut;
  - an overlap is counted only where a lease answer was sent: a newer leader
    elected while a lease still holds, with no read in between, is not counted;
  - the timeline's series (`available`, `confirmed`) and message latency stay
    in true time.

## Validation

- **Network:** drawn rates and their timers, the trace, the header, and the
  draws; nothing without drift; only named clocks; validation; once, before
  the start.
- **Cluster:** servers drift and clients do not; a fast follower deposes the
  leader under the vote lease alone and not under PreVote.
- **Lease:** a slow echo starts no later lease; one echo of five starts none.
- **Demo:** fast followers at seed 0; the scaled fault under drift, its floor
  of 1; the refused rate, on the command line and in a plan; overlaps counted
  at rates 100, 250, 500, 1000.
- **Metrics, plans, command line, laboratory:** each new field and column.
- **Unchanged:** every earlier fixture and committed dataset.
- **A mutation probe and the pre-registered experiment.**

## Relationships

Extends [ADR-0024](0024-lease-reads.md) (clocks, the clock fault, leases),
relies on its voters' rules as corrected in v1.18 (items 3 and 7), and
corrects its limit on where a lease starts; uses [ADR-0007](0007-seeded-variability.md)
(keyed streams), [ADR-0011](0011-experiment-runner.md) (plans),
[ADR-0012](0012-prevote.md) and [ADR-0021](0021-membership-changes.md) (the
vote rules), and [ADR-0010](0010-swing-laboratory.md) (the laboratory's
script). Sources: Ongaro 2014, §6.4.1, Figure 6.3, §4.2.3, §9.
