---
title: "EXP-0034 — Sessions, continued: one session per registration, retried keep-alives, and an LRU bound"
type: experiment
status: verified
created: 2026-10-24
updated: 2026-10-24
tags: [chronos]
---

# EXP-0034 — Sessions, continued: one session per registration, retried keep-alives, and an LRU bound

## Question and hypothesis

Three questions about sessions as
[ADR-0030](../05-decisions/0030-sessions-continued.md) continues them (Ongaro
2014, §6.3), on the `sessions` demo of
[EXP-0027](EXP-0027-session-expiry.md):
1. **Registrations not run twice.** Do clients that keep a registration's
   number on every attempt open exactly one session each, under loss, where
   EXP-0027's clients opened extra ones?
2. **Retried keep-alives.** How much less often does a client that keeps its
   session alive lose it ("expired too soon", §6.3) when keep-alives are
   retried, and how does a leader clock that drifts (ADR-0029) change that?
3. **An LRU bound** (§6.3: "an upper bound on the number of sessions ... using
   an LRU (least recently used) policy"). What does a bound of 5, 4, or 3 open
   sessions cost the six clients, and does it ever evict a client that is
   alive?

**Scenario:** the `sessions` demo (ADR-0023 item 14), unchanged: five servers,
latency 2, timeouts 20–40, heartbeat 8; the steady client n6 (keep-alive every
20 ticks), the client n7 (writes `x=1`…`x=5`, handed `y=1` at t=117 and `z=1`
at t=260, cut off from every server from t=120 to t=220, then follows the
demo's policy), and the visitors n8–n11 (register at t=40, 60, 80, 100, write
three commands each); all exactly once with a retry timeout of 20; the run ends
at t=400. `-retried` gives every client ADR-0030's retries.

### The mechanism, derived before registration

**Registrations.** A registration is appended again when its answer was lost
or late and the client tried again. EXP-0027's clients use a new number for
each attempt, so each appended attempt opens a session. ADR-0030's clients
keep the number, so every later appended attempt finds the session the first
opened. Without a timeout and without a bound no session closes, so every such
attempt is a copy: exactly six sessions open, and the copies are the extra
sessions EXP-0027's clients opened. The two runs of a pair differ in their
timing only after a keep-alive is lost or refused, usually after the
registrations.

**Keep-alives.** Activities of the steady client n6 are the entries of its
keep-alives, 20 ticks apart. Its session expires when an entry's time passes
its last activity by more than 60.
- Without retries, one lost keep-alive is noticed at the next interval, which
  moves the guess to the next server; that keep-alive is refused, and the next
  one reaches the leader: 60 true ticks after the last activity, so one tick of
  jitter, or a leader clock faster than the client's, expires the session.
- With retries, a lost attempt is sent again after the retry timeout (20) to
  the next server, refused, and sent at once to the leader: about 44–46
  ticks (20 + 20 + 2·2, plus jitter). Two attempts lost in a row: about 66–71
  ticks, expired.
- The two arms' sets of runs are not nested: a retried keep-alive can lose
  its session where the unretried one kept it, when retries shift which
  messages are lost (dev, 50‰: seed 79 lost n6's session only with retries;
  with drift 47, seeds 60 and 79; at 100‰, seeds 60, 75, and 98).
- **Drift 47:** the log's time runs at the leader's rate ρ. 60 true ticks are
  more than 60 log ticks whenever ρ > 1000 (elections favour fast clocks,
  ADR-0029); 44–46 true ticks exceed 60 only above ρ ≈ 1300. A leader change
  can also make the log's time jump by the difference of the two clocks.

**Without loss** no keep-alive or registration goes unanswered, except n7's
keep-alive when its answer is in flight at the cut (t=120). Retried, it stays
outstanding through the cut beside `y=1`; after the heal, at a timeout of 60
both are answered that the session expired (two expired answers instead of
one); at 0 and 150 it changes nothing measured.

**The bound, at seed 0 without jitter** (the latest entry of each open session
when a visitor's registration applies, read from the run without a bound):
- index 9 (n9, t=66): n6 at 2 (only its registration; its first keep-alive is
  index 12), n7 at 7, n8 at 8;
- index 16 (n10, t=86): n6 12, n7 14, n8 11, n9 15;
- index 22 (n11, t=106): n6 19, n7 17, n8 11, n9 18, n10 21.

So:
- **bound 5:** only index 22 is at the bound; n8, which finished writing, goes.
  Nobody loses anything: 1 eviction, 0 lost sessions, 19 commands.
- **bound 4:** n8 goes at index 16, and n7 at index 22: it is alive, but its
  last write was index 17 and its next keep-alive is due at t=108. Its
  keep-alive is answered expired at t=114. Stopping, n7 loses `y=1` and `z=1`
  (17 commands) with no timeout at all. Registering again (index 27, evicting
  n9), its answer is dropped at the cut; ADR-0030's client then repeats the
  number until the heal, and the copy is a duplicate (0 or 1 copies by the
  leader's phase), while EXP-0027's client opens one more session for it.
- **bound 3:** n6 goes at index 9, before its first keep-alive; from then on
  every registration, its own included, evicts a client in use (5 evictions
  and 3 lost sessions stopping, 7 and 4 registering again).
- Without jitter, every seed whose first leader is elected before t=40 and
  keeps leading runs these same steps, shifted by a few ticks. The shift
  decides only whether an answer in flight at the cut is dropped: the 0 or 1
  copies above, and the one or two expired answers of RA6.
- **Under loss,** delays reorder who was used last: at bound 5 a live client
  (n6 between keep-alives, or n7 before its keep-alive) can be the least
  recently used when n11 registers.

### Hypotheses, committed before any run

**Retries (`exp-0034-retries`, 6000 runs):**
- **RA0 (control):** every row of `sessions-stop` and `sessions-reregister` at
  drift 0 in EXP-0027's three conditions equals EXP-0027's row of the same
  scenario, cluster, seed, jitter, and loss in EXP-0027's 32 columns, and the
  18 summary rows likewise (procedure below).
- **RA1 (safety):** `violations` = 0 in all 6000 runs.
- **RA2 (one session per registration):** in all 1000 `-retried` runs at
  timeout 0, `registrations` = 6 and `sessions_live` = 6. In all 3000 runs
  without retries, `duplicate_registrations` = 0.
- **RA3 (the copies are the extra sessions):** at timeout 0, in each of the
  three lossy conditions and each policy, at least 95 of 100 seeds have
  `registrations` − 6 of the run without retries equal to
  `duplicate_registrations` of the run with them; and
  `duplicate_registrations` > 0 in at least 15 of 100 `-retried` runs at 50‰
  (with and without drift) and at least 40 of 100 at 100‰, per policy.
- **RA4 (retried keep-alives keep the steady client's session):** at timeout
  60, `sessions-stop` with and without retries, counting runs whose trace has
  `NOTE n6 SessionLost` (procedure below):
  - none of the 400 loss-free runs;
  - in each lossy condition, fewer runs with retries than without;
  - with retries at most 12 of 100 at 50‰, at most 15 at 50‰ with drift 47,
    and at most 40 at 100‰; without them at least 10, 20, and 30.
- **RA5 (drift eats the unretried margin):** without retries, at least 3 more
  runs lose n6's session at 50‰ with drift 47 than at 50‰ without drift.
- **RA6 (without loss, only n7's late answers change):** in all 1200
  loss-free pairs (policy, timeout, jitter, seed), the `-retried` run equals
  its twin in `violations`, `client_completed`, `client_executed`,
  `client_duplicates`, `registrations`, `sessions_expired`, and
  `sessions_live`; `expired_replies` are equal at timeouts 0 and 150, and at 60
  the `-retried` run has 1 or 2 where its twin has 1.

**The bound (`exp-0034-bound`, 4800 runs):**
- **RB0 (control):** every `sessions-stop` and `sessions-reregister` row with
  `max_sessions` = 0 equals EXP-0027's timeout-0 row in EXP-0027's 32 columns,
  and the 6 summary rows likewise.
- **RB1 (the bound holds):** `violations` = 0 in all 4800 runs; in every run
  with a bound B, `sessions_peak` = B and `sessions_live` ≤ B.
- **RB2 (without jitter, exactly):** at least 90 of 100 seeds have
  `first_leader_tick` < 40 and `leader_terms` = 1 in every jitter-0 run, and
  every such seed has exactly:

  | Bound | Policy | `sessions_evicted` | `sessions_lost` | `registrations` | `client_completed` | `client_duplicates` |
  |---|---|---|---|---|---|---|
  | 5 | either | 1 | 0 | 6 | 19 | 0 |
  | 4 | stop | 2 | 1 | 6 | 17 | 0 |
  | 4 | reregister | 3 | 1 | 7 | 19 | 0 |
  | 3 | stop | 5 | 3 | 8 | 16 | 0 |
  | 3 | reregister | 7 | 4 | 10 | 19 | 0 |

  in both client variants, except `sessions-reregister` without retries at
  bound 4, which has `registrations` and `sessions_evicted` larger by its
  twin's `duplicate_registrations` (0 or 1).
- **RB3 (a bound one below the clients, without loss):** at bound 5, in all
  800 runs without loss: `sessions_evicted` = 1, `sessions_lost` = 0,
  `client_completed` = 19.
- **RB4 (under loss, LRU evicts a live client):** at bound 5 with 50‰,
  `sessions_lost` ≥ 1 in at least 20 of 100 runs of each scenario.
- **RB5 (commands are lost only with a session):** in all 4800 runs,
  `client_completed` < 19 only when `sessions_lost` ≥ 1.
- **RB6 (a tighter bound costs more):** in each scenario and condition, the
  runs with `sessions_lost` ≥ 1 are no fewer at bound 4 than at 5, and no fewer
  at 3 than at 4; and every run at bound 3 has `sessions_lost` ≥ 1.

**Exploratory, with no prediction:**
- `keepalive_retries` per arm; runs where n6 lost its session with retries,
  traced: were two attempts in a row lost?
- `sessions_lost` > 1 at timeout 60 (n7 always loses one) with and without
  retries; n7's expiry at 150 under loss.
- Leader changes under drift 47 and what they did to the log's time.
- At bound 5 with loss, EXP-0027's clients against ADR-0030's: evictions and
  lost sessions (do extra sessions push live clients out?).
- Registrations that opened two sessions, and whether the client used the
  second (traceable from two `EntryApplied ... command=register,
  request=nX#r, duplicate=false` lines with the same request): ADR-0030's
  Limits name a session no client uses. `registrations` counts a reopened
  registration twice.
- Commands run twice (`client_duplicates`) under a bound with `reregister`.

**Known before registration:**
- Unit tests: `SessionRetentionTest`, the new `SessionClientTest`,
  `SessionsScenarioTest`, `RaftClusterTest`, `RunMetricsTest` cases, among them
  the seed-9 copy (`registrations` 7 → 6 with one copy) and the bound of 4 at
  seed 0.
- The golden master `sessions reregister retried=on maxsessions=4 expiry=0`
  at seed 0, checked by hand, and the fixture `experiment-retention.plan`
  (seeds 1–2).
- A floor violation found while planning, corrected before ADR-0030 (its
  Context; the step-0 commit).
- **Development runs of both plans on seeds 1–100** (10 800 runs), which shaped
  these hypotheses:
  - controls: EXP-0027's plan on seeds 1–100 gives the same 1800 run rows and
    18 summary rows as the control arms of the retries plan, and the same 600
    and 6 as the bound plan's (the procedures below, `cmp`);
  - 0 violations; no run without retries had a copy;
  - timeout 0 with retries: 6 sessions in all 1000 runs; copies in 27, 58, and
    25 of 100 runs (50‰, 100‰, 50‰ with drift 47), per policy; the pairing of
    RA3 held in all 600 lossy pairs;
  - n6 lost its session at 60 (stop): without retries 0, 0, 19, 47, 32 of 100
    (jitter 0, jitter 1, 50‰, 100‰, 50‰ with drift 47); with retries 0, 0,
    6, 28, 7. At drift 47 the first leader ran faster than 1000 in 57 runs, and
    n6 lost its session in 24 of those and 8 of the other 43 (without
    retries). Seed 27 with retries, traced: keep-alive 6 was lost at t=173,
    and its resend to the leader at t=198; activity came at t=226, 71 ticks
    after the last;
  - without loss, all 1200 pairs as in RA6; at 60, two expired answers in 76
    of 100 seeds at jitter 0 and 43 at jitter 1;
  - the bound: peak equal to the bound in every bounded run; all 100 seeds
    qualified at jitter 0, each with the table's values (copies at bound 4
    with reregister: 24 of 100); bound 5 without loss: 1 eviction and nothing
    lost in all 800 runs; bound 5 at 50‰: a session lost in 34, 34, 37, 37 of
    100 (stop and reregister with retries, then without); runs with a lost
    session at bounds 5, 4, 3: 0, 100, 100 (jitter 0), 0, 78, 100 (jitter 1),
    34–37, 89, 100 (50‰); no run completed fewer than 19 without a lost
    session (at 100‰ in the retries plan, 60 runs did: not in this plan);
  - the revised build (after the plan audit) gave byte-identical CSVs for
    both plans and the same counts;
  - the count thresholds were set so that each one's chance of failing,
    were the held-out seeds to behave like the development seeds, is below
    1% (computed exactly: binomial for one arm, the difference of a
    trinomial for paired counts; the largest is RA5's, 0.73%).

None of these used seeds 101–200.

**Counterexamples:**
- RA0, RB0: any differing cell.
- RA1, RB1: any violation; a bounded run with a peak other than its bound, or
  more sessions open at the end than the bound.
- RA2: a `-retried` run at timeout 0 with other than 6 sessions opened or open;
  a copy in a run without retries.
- RA3: more than 5 unpaired seeds in some group; fewer runs with copies than
  the thresholds.
- RA4: n6 losing its session in a loss-free run; a lossy condition where the
  retried runs are not fewer; a count beyond its threshold.
- RA5: fewer than 3 more runs at drift 47.
- RA6: any differing pair outside `expired_replies`, or an `expired_replies`
  pair other than allowed.
- RB2: fewer than 90 qualifying seeds, or a qualifying seed with another value.
- RB3: any run at bound 5 without loss with another eviction count, a lost
  session, or fewer than 19 commands.
- RB4: fewer than 20 runs with a lost session in some scenario.
- RB5: any run with fewer than 19 commands completed and no lost session.
- RB6: an order broken in some scenario and condition, or a run at bound 3
  with no lost session.

## Method and controls

- **Plans:** [exp-0034-retries.plan](data/exp-0034-retries.plan) (four
  scenarios, three timeouts, five conditions) and
  [exp-0034-bound.plan](data/exp-0034-bound.plan) (four scenarios, four
  bounds at timeout 0, three conditions), seeds 101–200, 10 800 runs. Both
  measure clients, expiry, and retention.
- **Seeds:** the same held-out seeds as EXP-0027, so the control arms repeat
  its committed rows.
- **Seeds used before registration.** Development runs used seeds 1–100
  only, with one exception the build audit reported: the plan audit's random
  property stories took their network seeds from 1–6500, which include
  101–200. Those stories were scripted clusters with random faults, not this
  record's scenarios, plans, or conditions, and nothing from them enters a
  threshold here. Later audits draw network seeds from 1–100 only.
- **Pairing** uses the identity columns: seed, jitter, loss, drift, and the
  cluster's timeout and bound, across the scenarios.
- **The controls (RA0, RB0).** From the repository root, with the datasets in
  `docs/06-experiments/data/`:

  ```sh
  D=docs/06-experiments/data; T=$(mktemp -d)
  grep -E '^sessions-(stop|reregister),' $D/exp-0027-runs.csv > $T/old.csv
  awk -F, '($1=="sessions-stop"||$1=="sessions-reregister") && $10==0 && $9!=100' \
      $D/exp-0034-retries-runs.csv | cut -d, -f1-9,11-33 > $T/new.csv
  cmp $T/old.csv $T/new.csv                    # 1800 rows
  grep -E '^sessions-(stop|reregister),' $D/exp-0027-summary.csv > $T/olds.csv
  awk -F, '($1=="sessions-stop"||$1=="sessions-reregister") && $9==0 && $8!=100' \
      $D/exp-0034-retries-summary.csv | cut -d, -f1-8,10-102 > $T/news.csv
  cmp $T/olds.csv $T/news.csv                  # 18 groups
  grep -E '^sessions-(stop|reregister),5,20,40,8,0,' $D/exp-0027-runs.csv > $T/oldb.csv
  awk -F, '($1=="sessions-stop"||$1=="sessions-reregister") && $7==0' \
      $D/exp-0034-bound-runs.csv | cut -d, -f1-6,8-33 > $T/newb.csv
  cmp $T/oldb.csv $T/newb.csv                  # 600 rows
  grep -E '^sessions-(stop|reregister),5,20,40,8,0,' $D/exp-0027-summary.csv > $T/oldbs.csv
  awk -F, '($1=="sessions-stop"||$1=="sessions-reregister") && $7==0' \
      $D/exp-0034-bound-summary.csv | cut -d, -f1-6,8-102 > $T/newbs.csv
  cmp $T/oldbs.csv $T/newbs.csv                # 6 groups
  ```

  The retries runs file has 38 columns: nine identity columns, `drift` tenth,
  EXP-0027's 23 measured columns (11–33), and the five retention columns; its
  summary has 122 (nine group columns, `runs`, and 28 metrics × 4). The bound
  runs file has `max_sessions` seventh. EXP-0027's runs file has 32 columns and
  its summary 101. The rows keep scenario, cluster, condition, and seed order,
  so the filtered files line up. Any difference stops the analysis until it is
  explained.
- **RA4's count,** from the same jar, for the 1000 `stop` runs at timeout 60:

  ```sh
  for arm in "" "retried=on"; do
    for c in "0 0 0" "1 0 0" "1 50 0" "1 100 0" "1 50 47"; do
      set -- $c; n=0
      for s in $(seq 101 200); do
        java -jar build/chronos.jar sessions stop $arm seed=$s jitter=$1 loss=$2 drift=$3 expiry=60 \
          | grep -q "NOTE n6 SessionLost" && n=$((n+1))
      done
      echo "arm=${arm:-plain} jitter=$1 loss=$2 drift=$3 runs=$n"
    done
  done
  ```

  That command runs the same scenario as the plan's `sessions-stop` and
  `sessions-stop-retried` rows at timeout 60 (a unit test checks it).
- **The run:** the plans and these hypotheses are committed and pushed before
  the first run on seeds 101–200. The run is from a clean worktree at that
  commit: `java -jar build/chronos.jar report docs/06-experiments/data/exp-0034-retries.plan OUT`
  and the same for the bound plan; the datasets are committed separately. The
  plans name no charts.

## Results

Run at `17f599d` from a clean worktree, Temurin 25.0.4.1+1, Linux 6.18: 10 800
runs. Datasets in [data](data/), committed at `311817d`:
`exp-0034-retries-runs.csv`, `exp-0034-retries-summary.csv`,
`exp-0034-bound-runs.csv`, and `exp-0034-bound-summary.csv`. The controls ran
first, by the commands above; RA4's counts came from the same build.

| Hypothesis | Result |
|---|---|
| RA0 control | **Supported:** the 1800 control rows and their 18 summary rows equal EXP-0027's in its 32 columns |
| RA1 safety | **Supported:** `violations` = 0 in all 6000 runs |
| RA2 one session per registration | **Supported:** all 1000 `-retried` runs at timeout 0 opened 6 sessions and ended with 6 open; none of the 3000 runs without retries had a copy |
| RA3 the copies are the extra sessions | **Supported:** the pairing held in all 100 seeds of each lossy group; runs with copies: 30, 53, and 31 of 100 (50‰, 100‰, 50‰ with drift 47), in both policies (thresholds 15, 40, 15) |
| RA4 retried keep-alives keep the session | **Supported:** n6 lost its session in no loss-free run; with and without retries, 5 and 19 runs at 50‰, 28 and 39 at 100‰, 4 and 28 at 50‰ with drift 47 (thresholds at most 12, 40, 15 with retries; at least 10, 30, 20 without) |
| RA5 drift eats the unretried margin | **Supported:** without retries, 28 runs at drift 47 against 19 without drift: 9 more (at least 3 predicted) |
| RA6 without loss, only late answers change | **Supported:** all 1200 loss-free pairs equal in the seven columns; `expired_replies` equal at timeouts 0 and 150; at 60 the `-retried` run had 2 where its twin had 1 in 78 of 100 seeds at jitter 0 and 44 at jitter 1, in both policies, and 1 otherwise |
| RB0 control | **Supported:** the 600 unbounded rows and their 6 summary rows equal EXP-0027's timeout-0 rows |
| RB1 the bound holds | **Supported:** `violations` = 0 in all 4800 runs; every bounded run peaked at its bound and ended at or below it |
| RB2 without jitter, exactly | **Supported:** all 100 seeds qualified, and every one had the table's values, in all four scenarios |
| RB3 a bound one below the clients, without loss | **Not supported:** 796 of the 800 runs had 1 eviction, nothing lost, and 19 commands; the other 4 are seed 164 at jitter 1, in all four scenarios, with 2 evictions and 1 lost session (19 commands still completed) |
| RB4 under loss, LRU evicts a live client | **Supported:** runs with a lost session at bound 5 and 50‰: 44, 44, 39, 39 (stop, reregister, and their `-retried` twins; threshold 20) |
| RB5 commands are lost only with a session | **Supported:** no run completed fewer than 19 commands without losing a session |
| RB6 a tighter bound costs more | **Supported:** runs with a lost session at bounds 5, 4, 3: 0, 100, 100 without jitter; 1, 85, 100 with jitter 1; 44, 93, 100 (39, 93, 100 with retries) at 50‰; every run at bound 3 lost a session |

**RB3's counterexample, traced** (`sessions stop retried=on maxsessions=5
expiry=0 seed=164 jitter=1`): the first leader, n5, was elected at t=53, after
the visitors began to register at t=40, so the registrations of n8, n6, n7,
and n9 applied together at indexes 2 to 5 (t=65 to 72). n6's first keep-alive
was index 14; n8 wrote at 6, 10, and 15; n7 at 7, 9, 13, and 18; n9 at 8, 11,
and 16; n10 registered at 12 and wrote at 17. When n11's registration applied
at index 19 (t=111), n6, alive and between keep-alives, was the least recently
used and was evicted (`SessionLost` at t=119); its new registration at index 25
evicted n8, which had finished. The mechanism named a live client as the least
recently used only under loss; a late first election reorders the same way
without loss. In the other 99 seeds the first leader came before t=40 or kept
the order of the development runs (one more seed at jitter 1 had its first
leader at 40 or later, without this effect).

**Exploratory** (no prediction):
- **Retried keep-alives** per `-retried` run: 5.3 without loss (n7's keep-alive
  retried through the cut), 6.8 at 50‰, 8.1 at 100‰, 7.4 at 50‰ with drift 47.
- **More than one lost session at timeout 60** (`stop`; n7 always loses one):
  22, 49, and 30 runs without retries at 50‰, 100‰, and 50‰ with drift 47; 9,
  44, and 8 with them.
- **Bound 5 at 50‰:** evictions 178 and 201 (stop, reregister) without
  retries, 131 and 150 with them; lost sessions 56 and 56 against 47 and 47;
  copies only with retries (40 and 43). The extra sessions of EXP-0027's
  clients push more clients out.

## Analysis and limitations

- **Registrations ran once per open session,** as derived: every retried
  client opened exactly one session at timeout 0, and its copies were exactly
  the extra sessions EXP-0027's clients opened.
- **Retried keep-alives cut lost sessions** by a factor of about four at 50‰
  (19 to 5) and seven with drift 47 (28 to 4), but only by a quarter at 100‰
  (39 to 28), where two attempts in a row are lost often enough.
- **A leader clock that drifts eats the unretried margin:** 60 true ticks are
  more than 60 log ticks under a fast leader, and drift 47 added 9 lost
  sessions without retries.
- **The LRU bound evicts a live client** whenever the order of use departs
  from the order of need: under loss in about two fifths of the runs at bound
  5, and, as the held-out seeds showed, without loss when the first election is
  late. RB3's "never without loss" was too strong: a bound one below the
  number of clients is safe only while each client's last entry comes before
  the next registration.
- **Limits:** one demo, one cluster and timing; no leader-side check for
  registration copies (a copy of an evicted or expired session's
  registration opens a new session, ADR-0030); the bound is configuration, not
  snapshot state; finite seeded runs are evidence, not proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-24 | `17f599d` | 10 800 runs on seeds 101–200; RA0–RA6, RB0–RB2, and RB4–RB6 supported; RB3 not supported (seed 164 at jitter 1) |

[EXP-0027](EXP-0027-session-expiry.md) ·
[ADR-0030](../05-decisions/0030-sessions-continued.md) ·
[Experiments](index.md)
