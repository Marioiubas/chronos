---
title: "Explain-back study plan"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-11-17
tags: [chronos]
---

# Explain-back study plan

For every milestone, first trace an example manually, then change one rule and
predict the effect, then check the code/test evidence. Keep answers in your own words.

To prepare a defense, start with the [core study path](core-study-path.md):
twenty-one of these items, in order, each with its code, test, and experiment.

1. **Values and encapsulation:** explain why negative time is rejected at creation;
   show how a queue can be corrupted if its sort keys are mutable.
2. **Interfaces and polymorphism:** write two small action implementations. Explain
   how the scheduler can invoke both through the same contract.
3. **Composition and responsibility:** contrast scheduler ownership with exposing
   a queue. State which class should know how a demo formats output.
4. **Deterministic algorithms:** manually order `(10,0), (2,1), (10,2)` and insert
   another `(10,3)` from the first callback. Explain the resulting trace.
5. **Failure and testing:** distinguish budget exhaustion, callback failure, and
   invalid input. Explain why only callback failure freezes the run.
6. **Future state machines:** draw a Raft term/role transition and identify durable
   versus volatile state without writing Raft yet.
7. **Exceptions and test strength (2026-10-20 audit):** explain why
   `throwUndeclared` in the scheduler test compiles even though it throws a checked
   exception through a lambda that declares none. Then change `processed == maxEvents`
   to `processed > maxEvents` in a scratch copy, predict which test fails, and run
   it. Explain why the older zero-time-loop test could not detect that bug.
8. **Optional refactor exercise:** the scheduler encodes idle/advancing/failed with
   two booleans. Sketch an `enum` alternative and argue which is easier to defend.
   Do not merge it unless it makes an invariant clearer.
9. **Predict the five-node trace (v0.2):** using only the link table in
   [EXP-0005](../06-experiments/EXP-0005-five-node-flood-trace.md), write the flood
   trace by hand, then compare with `java -jar build/chronos.jar`. Explain why n3
   first hears the rumor via n2 and not directly from n1, and why #2, #4, #6 arrive
   in that order at t=4.
10. **Change one rule and predict (v0.2):** set the n1–n3 latency to 2 in a scratch
    copy. Predict the new first path to n3 and the new message count, then run it.
11. **Capabilities (v0.2):** explain why sending through a stashed or borrowed
    `NodeContext` must throw (test `contextIsScopedToItsNodeAndCallback`), and what
    real-world property of distributed nodes that protects.
12. **Seeded streams (v0.2.1):** explain what would change in
    `linkStreamIgnoresTrafficOnOtherLinks` if the whole network shared one stream.
    Then check the seeded demo's footer by hand: why is `draws=10`?
13. **Trace an election (v0.3):** in `java -jar build/chronos.jar raft`, three nodes
    become candidates in term 1. Explain from the trace why n1 wins and why every
    other vote request in term 1 is refused. Then explain why n4 still shows
    `votedFor=n4` after following n2 in term 2.
14. **Even clusters (v0.3):** compute the majority for 4 nodes. Explain why `>=`
    instead of `>` passes every 5-node test, and what `halfOfAnEvenClusterIsNotAMajority`
    adds.
15. **Catch-up after recovery (v0.4):** in `java -jar build/chronos.jar replicate`,
    find `RECOVER n2` at t=120. Explain from the durable state why n2's first
    AppendEntries at t=125 (with `prevLogIndex=2`) succeeds at once, and why n2
    then applies four entries starting from index 1 again.
16. **The current-term rule (v0.4):** read `leaderCommitsEarlierTermsOnlyThroughItsNoop`.
    At t=12, index 1 is stored on n1 and n3, a majority of 3. Explain why the
    leader must still not commit it by counting, and what the no-op changes
    (Raft paper, Figure 8).
17. **A write that was never committed (v0.4):** in
    `java -jar build/chronos.jar partition minority-leader`, n1 appends `a=1`, and
    the entry later disappears. Explain why that is not a safety violation, what
    n1's commit index was, and which test would fail if a minority could commit.
18. **Composition over Swing inheritance (v0.5):** explain why `LabPanel` owns a
    `JPanel` instead of extending one. Then explain the stack overflow that
    happened when the canvas method was called `paint` inside the anonymous
    `JComponent`: which `paint` did the call resolve to, and why?
19. **Headless parity (v0.5):** run `java -jar build/chronos.jar script
    src/test/fixtures/lab-session.script` and explain why pressing the same
    buttons at the same ticks in the window must give this exact trace. Which
    test checks it, and why does the step size not matter?
20. **Rewind (v0.5):** explain why rewinding re-executes from tick 0 instead of
    restoring saved objects. What would have to be deep-copied otherwise?
21. **Where an interface lives (v1.0):** `Scenario` is declared in `experiment`
    but implemented in `app`. Draw the package arrows for both placements, and
    explain which one `check-architecture` would reject and why.
22. **A metric is a definition (v1.0):** read `finalTermIsTheHighestNotTheLastObserved`.
    Explain why "the term of the last observation" is a different, wrong
    definition, and which run produces the difference.
23. **Reading a dataset (v1.0):** open
    [exp-0011-summary.csv](../06-experiments/data/exp-0011-summary.csv). From
    the columns alone, find the mean `first_leader_tick` at 300‰ and the number
    of runs that did not converge. Then explain what the provenance line proves
    and what it does not.
24. **Pre-registration (v1.0):** explain why EXP-0011's hypotheses were committed
    before the run, and why the 12 non-converged runs are reported instead of
    being dropped.
25. **PreVote by hand (v1.1):** run `java -jar build/chronos.jar partition
    majority-leader prevote=on` and find t=110 and t=177 in the trace. Explain why
    n2 and n3 never raise their term while cut off, and why the leader's
    heartbeat after the heal returns them to follower *in the same term*. Then
    run it without `prevote=on` and compare the final terms.
26. **A proposal is not a term (v1.1):** in `RaftNode.onMessage`, explain why a
    `PreVote` with a higher term must not be adopted, while a refused
    `PreVoteReply` with a higher term must be. Which test fails if either is
    swapped?
27. **The cost (v1.1):** with PreVote and no loss, why is the first leader exactly
    4 ticks later in every seed (EXP-0014)? Why can two pre-candidates both pass
    and then split the real vote, and where did that cost show up in EXP-0013?
28. **CheckQuorum by hand (v1.2):** run `java -jar build/chronos.jar stale-leader
    prevote=on checkquorum=on`. Find the quorum checks at t=91 and t=111.
    - Explain why the check at t=91 still passes, 11 ticks after the cut.
    - Explain why `x=1` to `x=3` are lost and `x=4` to `x=8` are refused.
    - Then run it without `checkquorum=on` and compare the outcomes.
29. **Two features that need each other (v1.2):** using EXP-0015, explain why
    CheckQuorum *without* PreVote makes the cut-off node depose the other side's
    leader at the heal, and why PreVote prevents it. Which line of `RaftNode`
    makes the stepped-down node a pre-candidate rather than a candidate?
30. **A cost under loss (v1.2):** in EXP-0016, no leader stepped down at 100‰,
    but 12 of 30 did at 300‰ with PreVote.
    - Explain the mechanism from the seed-1 trace in EXP-0015.
    - Explain why the pre-registered estimate was too low.
    - Explain which configuration value would lower the cost.
31. **A timeline by hand (v1.3):** for `stale-leader prevote=on checkquorum=on`,
    predict from the trace the ticks without an available leader (24), the
    stale ticks (31), and the settled tick (104). Then check them with
    `timeline` on a one-run plan. Why does the cut at t=80 count as
    unavailable *at* t=80?
32. **"Available" is a definition (v1.3):** in `Timeline.available`, explain each
    condition: up, majority of all members on the same side, and no higher
    term. Which test fails if the term check is removed? What can the
    definition *not* see (ADR-0014)?
33. **Settling or diverged? (v1.3):** using EXP-0018's timeline table, show for
    EXP-0011's 12 non-converged runs that each was settling when the horizon
    cut it off. Why was this a manual replay in v1.0 and a query now?
34. **A cluster line by hand (v1.4):** write a plan with `scenario stale-leader`
    and `cluster nodes=7 timeout=20-40 heartbeat=8`, run `experiment`, and find
    the four new columns. Then add `scenario partition-minority-leader` and
    `cluster nodes=4 timeout=20-40 heartbeat=8`. Explain the error, and why it
    appears before any run (`ExperimentRunner.requireRunnable`).
35. **The control (v1.4):** explain why EXP-0019's five-node, heartbeat-8 rows
    must equal EXP-0016's, and which code makes that true (`ClusterShape.of`,
    `applyTo`, and the demos' and scripts' own shapes). Which test checks it
    without running EXP-0019?
36. **Heartbeats per window (v1.4):** using EXP-0019, explain why PreVote alone
    lost a leader at heartbeat 12 but not at 4 or 8, and why CheckQuorum's cost
    rises from 0 to about 97 unavailable ticks between heartbeat 4 and 12. Then
    explain why a three-node cluster pays more for CheckQuorum than a
    seven-node one, while a seven-node cluster without options loses more
    leaders.
37. **The lost acknowledgement by hand (v1.5):** run `java -jar build/chronos.jar
    client at-least-once` and find t=58 (n1 appends x=3), t=60 (the followers
    store it), and t=61 (n1 crashes). Explain why the new leader must hold x=3,
    why it commits it without answering, and why x=3 then runs twice. Run
    `client exactly-once` and find `duplicate=true`.
38. **Sessions (v1.5):** in `RaftNode.apply`, explain why the sessions are
    rebuilt after a recovery instead of being stored, and why every server
    still makes the same decisions. Which monitor rule would catch a session
    that forgot a request?
39. **Same traffic, different outcome (v1.5):** explain why EXP-0020 found
    at-least-once and exactly-once runs identical in every message count, pair
    by pair. Then explain why H3 and H4 failed under loss, and what the
    pre-registration should have considered.

40. **The latency field (v1.6):** write a plan with two `cluster` lines, one
    with `latency=2` and one without, and explain the error. Then explain why
    the rule lives in `ExperimentPlan` and not in `ClusterShape.parse`, and why
    `latencyOr` exists.
41. **Only ratios matter (v1.6):** using EXP-0021, explain why cluster D (every
    length doubled, run twice as long) matched cluster C within tolerance, why
    H2 compares half of D's unavailable ticks, and what in the code keeps a
    simulation from being exactly scale-free (the timeout draws, ties).
42. **Latency and the client demo (v1.6):** with `latency=1`, run the client
    demo (for example through a plan) and explain why the leader answers before
    it crashes. Which line of `ClientScenario` assumes two ticks, and why was it
    not changed?

43. **The stale read by hand (v1.7):** run `java -jar build/chronos.jar
    stale-read local` and find t=80 (the cut), t=133 (`x=2` acknowledged), and
    t=136 (n1 answers `x=1`). Explain why n1 still believes it leads, and why
    the read is stale by the definition in `Reads`.
44. **ReadIndex by hand (v1.7):** run `stale-read read-index` and follow the
    first read at t=60–68 (`probe=1` to every peer, two echoes) and the second
    read from t=114 to t=286. Why can n1 not answer at t=116, and why do its
    refusals at t=263 change nothing for the reader?
45. **CheckQuorum against ReadIndex (v1.7):** EXP-0022 found no stale `LOCAL`
    read with CheckQuorum. Explain the timing window that still allows one,
    and why ReadIndex's guarantee does not depend on timing.
46. **A handover by hand (v1.8):** run `java -jar build/chronos.jar handover
    transfer` and find t=120 (the request and `TimeoutNow`), t=122 (n2 stands;
    n1 refuses `x=9` with hint n2), t=124 (n1 steps down), and t=126 (n2
    leads). Why could n1 send `TimeoutNow` at once, and why does n2 not need a
    pre-vote?
47. **A lost target by hand (v1.8):** run `handover lost-target` and explain
    t=122 (the dropped `TimeoutNow`), t=140 (the abort), and why the election
    after t=141 split. Why does `TimeoutNow` go out only once?
48. **The cost measured (v1.8):** EXP-0023 found a transfer unavailable for 4–6
    ticks and a crash for 19–95. Derive both bounds from the timing, and say
    why the timeline counts a transferring leader as available.
49. **A snapshot by hand (v1.9):** run `java -jar build/chronos.jar catch-up
    snapshot=8` and find t=106 (n1's first snapshot), t=107 (the first
    `InstallSnapshot` to n2, dropped because n2 is down), t=301 (the install at
    index 24), and t=305 (entries 25–27 applied). Why does n2 discard its three
    entries, and what does the snapshot carry besides the values?
50. **A follower one reply behind (v1.9):** run `catch-up seed=108 jitter=1
    snapshot=32` and explain the install at t=352, although n2 had caught up
    fifty ticks earlier.
51. **The cost measured (v1.9):** EXP-0024 found that a threshold of 32
    changed nothing on the wire at jitter 0, and that a threshold of 4 made the
    recovered server install two snapshots in 87 of 100 seeds. Derive both from
    the schedule.
52. **An addition by hand (v1.10):** run `java -jar build/chronos.jar
    membership add` and find:
    - t=60: n1 starts the change and sends n5 the log from index 1;
    - t=64: n5's reply holds index 3, the round's target, after 4 ticks, so n5
      is ready and the configuration entry is appended at index 5;
    - t=68: the entry commits.
    Why does the leader start from index 1, and why may it append the entry at
    once here, when ADR-0021 says it must wait?
53. **A removed server by hand (v1.10):** run `membership remove`, then again
    with `leasevote=on`. Explain why n2's vote request at t=89 says
    `lastLogIndex=3`, why without the lease it deposes n1 although it can
    never win, and what the members answer with the lease.
54. **The bound measured (v1.10):** EXP-0025 found that additions committed in
    exactly 4×latency ticks up to latency 9 and never at 10 or 12, with a
    minimum election timeout of 20. Derive both from the catch-up rule. Then say
    why, at latency 10, the catch-up timer fires before the reply that arrives
    in the same tick.

55. **A window by hand (v1.11):** run `java -jar build/chronos.jar pipeline 4`
    and find:
    - t=40: four requests, `x=1` to `x=4`, all with `floor=1`;
    - t=46: n1's four successes;
    - t=48: the next four, with `floor=5`.
    Why does the run finish at t=72, and why does each session end with four
    numbers when `pipeline 1` keeps all sixteen?
56. **Writes out of order (v1.11):** run `pipeline 4 seed=5 jitter=2` and read
    n1's log: `x=3, x=1, x=4, x=2, …, x=10, x=9`. Which three writes count as
    reordered, and why can a window of 1 never reorder?
57. **A follower read by hand (v1.11):** run `readers follower` and follow
    reader n7:
    - t=45: four queries to n2;
    - t=47: n2's read-index request, named after the first;
    - t=53: the grant, with read index 2;
    - t=55: the first answer, and the next request for the other three;
    - t=63: their answers.
    Why do the other three wait for a second request instead of joining the
    first?
58. **The cost measured (v1.11):** EXP-0026 found read ticks of 288 or 336 at
    the leader and 496 or 600 at followers, and 42% fewer messages at the
    busiest server at jitter 0. Derive which leader gives which value, and say
    why the saving shrank to 28% at jitter 1.

59. **A session expiring by hand (v1.12):** run `java -jar build/chronos.jar
    sessions stop` and find:
    - t=46: three registrations applied, opening sessions 2, 3, and 4;
    - t=123: `y=1` applied at index 28, with time 119;
    - t=194: `SessionExpired[index=33, client=n7, session=3]` on n1;
    - t=247: n7's retry at index 36, `expired=true`, and n7's `SessionLost`.
    Why does the session expire at index 33 and not earlier, and why does it
    not expire at all with `expiry=150`?
60. **Stop or register again (v1.12):** run `sessions reregister` and find
    `y=1` at indexes 28 and 39. Why does Figure 6.1 refuse a request with no
    session record instead of opening one, and why does registering again run
    the command twice anyway?
61. **Time from the log (v1.12):** in `SessionExpiryTest`, a follower applies
    entries stamped 1 to 17 at t=31. Why does it expire session 2 before the
    entry of time 16, whatever its own clock says? What would go wrong if each
    server used its own clock?
62. **Expired too soon (v1.12):** EXP-0027 found that the steady client, which
    keeps alive every 20 ticks, lost its session in 19 of 100 lossy runs with a
    timeout of 60 and in none with 150. Trace one such run and say which
    messages were lost, and why one or two losses suffice.
63. **A lease by hand (v1.13):** run `java -jar build/chronos.jar drift lease
    1000` and find:
    - t=75: n1 sends round 8; the echoes arrive at t=79, so the lease runs
      to n1's reading 75 + 18 = 93;
    - t=80: the cut, and the reads at t=85 answered with `lease=true`;
    - the read handed at t=95, answered only at t=213, with `x=3`.
    Why is the lease 18 ticks long with a minimum election timeout of 20 and
    a bound of 1100, and why must it end before n3 can be elected?
64. **A slow clock (v1.13):** run `drift lease 100` and find `CLOCK n1
    rate=100` at t=80 and the first violation, at t=129. At what true tick
    does n1's clock read 93? Why is the read handed at t=125 stale but the
    one handed at t=115 not, although both were answered with `x=1`?
65. **Why the lease needs a vote rule (v1.13):** `RaftConfig` refuses a lease
    bound without the vote lease or PreVote. Describe a run with exact clocks
    in which a server that never heard from the leader wins an election while
    the old leader still answers under its lease. Which rule stops it?
66. **What the bound means (v1.13):** EXP-0028 found no stale read at rate
    500, twice the drift the bound of 1100 allows, and stale reads in 97 of
    100 runs at 100. Derive the margin the demo leaves, and say why "no stale
    read at 500" does not make 500 a safe bound.
67. **Confirmed by hand (v1.14):** in `TimelineTest`, n1 wins n2's vote at
    t=2 and n3's refusal reaches it at t=9, with a window of 5. Derive the
    `confirmed` series tick by tick, and say why a refusal counts as hearing
    from a follower.
68. **Two measures (v1.14):** why does `confirmed` never exceed `available`,
    and why can `unconfirmed_ticks` still be below `unavailable_ticks` in
    principle? (EXP-0029 never saw it.)
69. **PreVote under loss (v1.14):** EXP-0018 found PreVote's leader available
    at every tick up to 300‰; EXP-0029 found it unconfirmed in 85 of 100 runs
    at 300‰. Explain both with the pre-vote rule, and say what each measure
    can and cannot tell a client.
70. **A traced gap (v1.14):** in EXP-0029, seed 125 at 100‰ lost confirmation
    from t=173 to t=176. Using the losses recorded there, say why the gap
    began exactly at 173 and ended at 177.
71. **A literal script (v1.15):** in EXP-0030, both recorded changes applied
    in about one seed in five. Say why, using who receives `add n1 n6` and
    what a server that does not lead does with it, and say what a script
    would need to apply on every seed.
72. **Outside, by whose membership? (v1.15):** in `LabMembershipTest`, n6 is
    outside the membership before anyone leads, and inside at t=44, before
    its addition commits at t=48. Explain both with ADR-0021's rule that a
    server uses the latest configuration in its log.
73. **A compatibility constructor (v1.15):** `LabSetup` gained a component.
    Show how the seven-argument constructor keeps every earlier script and
    caller unchanged, and name the test that would catch a copy dropping the
    spares.
74. **The removed server in the lab (v1.15):** with the vote lease, EXP-0030's
    runs kept one leader while the removed n2's term kept rising. Explain why
    n2 stands again and again, and why nobody elects it.
75. **The price and the saving by hand (v1.16):** in `readers read-index
    batchreads=on`, derive the six round start ticks from the first window's
    arrival at t=47, then show why read ticks grow by exactly 44 and why the
    busiest server handles exactly 504 messages fewer (count `AppendEntries`
    and replies per window).
76. **The unsafe join (v1.16):** in `ReadBatchTest` T1, a leader that gave
    query 2 the outstanding round's number would answer it at t=14. Say which
    heartbeat n2's echo answers, why that echo proves nothing about a read
    that arrived after it was sent, and what a stale answer would need in a
    real cluster (ADR-0027, item 10).
77. **An echo answers its own term (v1.16):** state invariant I2′ (a reply of
    term T that echoes a round answers an `AppendEntries` of term T). Show
    where `onAppendEntries` enforces it since v1.14, and why the
    linearizability argument's third case was false without it after a crash.
78. **A membership of one (v1.16):** in T10, n2 is removed while query 1
    waits for an echo that never comes. Say why query 1 is answered only when
    query 2 arrives, with and without batching, and which line of
    `probeOrQueue` makes batching do the same.
79. **Held exactly where the twin reorders (v1.17):** `pipeline 4 fifo=on
    seed=1 jitter=2` holds five copies (t=47, two at t=51, two at t=62), and
    the same run without FIFO order reorders a write. Using the golden master,
    say why the two runs are the same up to the first hold, and derive by hand
    why, without loss and with one leader, a FIFO run holds a write exactly
    when its twin would have appended one before its predecessor (EXP-0032's
    H3).
80. **The old-session success (v1.17):** in `SessionClientTest`, a success for
    x=1's number from session 3 arrives at t=9, after the client registered
    again as session 9. Say what the FIFO client does with it and why, what
    would go wrong if it completed x=1 there, and why the guard applies only
    to clients with FIFO order (the non-FIFO twin in the same test).
81. **Log Matching in a proof (v1.17):** ADR-0028's argument has a case where a
    write's copy names no predecessor because the predecessor already
    succeeded. Explain why that copy cannot run at or below the index where
    the predecessor ran, using Leader Completeness and Log Matching for the
    leader that answered.
82. **Head-of-line blocking (v1.17):** in `LabClientsTest`, y=2 waits at n1
    from t=95 to t=136. Say what it waits for, why the leader needs no timer
    of its own, and which client timer brings y=1 back.

83. **The bound for a fast follower (v1.18):** in Claim L (ADR-0029 item 9),
    take a leader at 1000 whose round started at t=s, a lease of 18 ticks,
    and a follower that accepted the round at t=s+2 at 4000 per thousand.
    Derive by hand when the follower may vote again, and why a fast follower
    breaks the lease's promise exactly as a slow leader does. Then use the
    golden master `drift lease 4000 clock=followers` to say why no read was
    stale there (n1's lease ended at t=93; n5 led from t=96).
84. **The latest safe start (v1.18):** say why a lease counted from the
    arrival of its round's first echo can outlast that follower's promise,
    using the schedule in ADR-0029 item 8, and why no start later than the
    round's start is safe under a clock-drift bound alone.
85. **Clients keep exact clocks (v1.18):** `QueryAnswered.invokedAt` is the
    client's own reading. Explain how a client clock at 1186 per thousand
    would make the monitor call a read handed at t=55 stale after a write
    acknowledged at t=64, and what the monitor would need to drift clients'
    clocks too.

86. **The bound of four by hand (v1.19):** using the golden master
    `sessions reregister retried=on maxsessions=4 expiry=0`, list each open
    session's latest index when n10's and n11's registrations apply
    (indexes 16 and 22), and derive which session each evicts and why n7,
    which is alive, is evicted at index 22. Then derive EXP-0034's RB2 row
    for bound 4 with the stopping client (2 evictions, 1 lost session, 17
    commands) without running it.
87. **Why the floor waits for keep-alives (v1.19):** in
    `RaftClusterTest.aKeepAliveOnItsWayHoldsTheFloor`, say what floor x=0
    carried before the correction, why applying index 3 then made every
    server ignore index 4, and why a keep-alive refused where it went may
    leave the floor without retries but must stay in it with them (compare
    `aKeepAliveRefusedWhereItWentReleasesTheFloor` and
    `aRefusedRetriedKeepAliveStillHoldsTheFloor`).
88. **Not run twice, but only while open (v1.19):** using
    `SessionRetentionTest.aCopyAfterItsSessionExpiredOpensAnother` and ADR-0030
    item 3, explain why a copy of a registration opens a second session once
    the first has expired, how a copy sent before the answer arrived can open
    a session its client never uses, and what remembering registrations for
    ever would cost.
89. **Committing implies confirmed, mostly (v1.20):** prove ADR-0031's item 2
    (a commit of an entry appended within the window, under an unchanged
    membership, means a majority replied within the window), using
    `advanceCommitIndex`, `onAppendReply`, and the timeline's `heard`. Then
    find the exception in a real trace: `writes-every-10.script` at seed 45
    and 300‰ (`TimelineTest.aCommitCanOutlastTheRepliesItRestedOn` and the
    seed-45 case of `ExperimentCommandsTest`): which replies n4 had at
    t=108, 109, and 110, and why it is committing but unconfirmed only at
    t=109.
90. **The model behind EXP-0035's H4 (v1.20):** derive 360·p^(20/k) stalled
    ticks for a leader that stays in place with a write every k ticks, and
    the two effects of the client's retry rule it leaves out: about
    1 − (1 − p)² of the writes are sent to a follower first after a timeout,
    and about p(1 − p) of the commits are copies. Say which way each pushes
    the stalls, and why the model claims the size only within a factor of 2.
91. **The fixture by hand (v1.20):** from the replicate and pipeline demos'
    traces, derive the 87 stalled ticks of every loss-free replicate row and
    the 311 of pipeline-4 at seed 3 (and 307 at seeds 1 and 2) in
    `experiment-committing-timeline.csv`, and the 77 and 72 of replicate at
    seed 3 and 300‰. Explain why idle ticks after a demo's last command count
    as stalled.
92. **Four steps or one joint change (v1.21):** from the golden masters
    `membership-replace.trace` and `membership-replace-joint.trace`, derive
    12×latency for the four single-server steps (4L for each addition, 2L for
    each removal) and 6×latency for the joint change (one round trip each to
    catch up, to commit C_old,new, and to commit C_new): 24 and 12 ticks at
    latency 2. Say which acknowledgement commits C_old,new at t=68, and why n2
    and n3 end with `commit=4`.
93. **A learner caught up ahead (v1.21):** derive EXP-0036's
    membership_ticks = 2L + w from `RaftNode.startChange` and `catchUp`, and
    check it on `membership-add-ahead.trace` (w = 0, 4 ticks). Then find, on a
    development seed at latency 12, a run where an entry appended near the
    request makes w ≥ 20 and the addition abort, and say which timer fires
    first.
94. **C_old and C_new never decide alone (v1.21):** using the lemma in
    [Raft invariants](../04-distributed-systems/raft-invariants.md), explain
    why C_new is appended only after C_old,new commits, and why a candidate
    that knows only C_old cannot win after that. Then use
    `JointConsensusTest.aJointCandidateWithOnlyTheNewMajorityLoses` and
    `decisionsNeedBothHalvesAcrossACut` to say what each of the five call sites
    of `Membership.isMajority` would get wrong if it counted C_new alone.
95. **Why an heir appends C_new (v1.21):** in
    `JointConsensusTest.aJointCandidateNeedsBothMajoritiesAndCompletesTheChange`,
    n1 inherits C_old,new and appends C_new for a change it did not start.
    Explain what would happen if only the starting leader could leave the
    joint configuration, and why the heir refuses a removal at t=12 and again
    at t=15 (`anHeirRefusesChangesUntilItsOwnCNewCommits`) for two different
    reasons.
96. **Why `auto` equals `transfer` at jitter 0 (v1.22):** from
    `handover-auto.trace`, find when n1 last heard from each follower before
    t=120 and what match index each had. Derive from
    `RaftNode.mostCaughtUpMember` why n1 chooses n2, and why the trace differs
    from `handover-transfer.trace` in exactly three lines.
97. **A choice that differs (v1.22):** on development seeds 1–100, run
    `java -jar build/chronos.jar handover auto seed=S jitter=1` beside
    `handover transfer seed=S jitter=1` and find a seed where the targets
    differ. Show that the named target was one entry behind at the
    maintenance tick and the chosen one was not, and derive EXP-0037's bound
    of 9 ticks (3 + 3 + 3) for the chosen target to lead.
98. **Two election timeouts, not one (v1.22):** in `handover-down-auto.trace`,
    why is n2 not chosen at t=160? Then explain why
    `HandoverScenario.DOWN_TIMEOUTS` is 2: with one timeout, at jitter 1 the
    down server's last reply may still be within the leader's window, and only
    the writes it missed would keep it from being chosen. Say what an idle
    cluster would do then.
99. **What the leader cannot see (v1.22):** explain why a server that crashes
    in the tick of the request is chosen anyway when all are tied (the
    `lost-target` case), why a leader asked in its first round trip chooses by
    position alone, and why neither is a safety problem (Ongaro 2014, §3.10:
    `TimeoutNow` is "equivalent to the target server's clock jumping
    forwards quickly").
100. **Counting records (v1.23):** in `catch-up-snapshot4-anchor.trace`, count
    the records of each `InstallSnapshot` to n2 by hand (why does a snapshot at
    4 carry four records and one at 8 five?) and arrive at the summary's
    `snapshot-records=249` and `records-sent=502`.
101. **The anchor's window (v1.23):** in the same trace, find n2's last reply
    before its crash, and derive why the messages of t=67, 72, and 75 are
    anchored at 4 while the one of t=82 is a snapshot. Then explain, from
    `RaftNode.anchorsAtSnapshot`, why the heartbeat of t=307 is anchored at 28,
    and why the anchor cannot install a wrong state (§5.1: the consistency
    check decides).
102. **Chunks and the bandwidth (v1.23):** in
    `catch-up-wide-snapshot8-chunk4-bandwidth2.trace`, derive the delivery ticks
    303, 309, 315, 321, 327, and 333 of the six chunks from the latency, the
    bandwidth, and the follower's answers, and why a whole snapshot of the same
    state arrives at t=305 (`floor(24 / 2) = 12`).
103. **Why no queue (v1.23):** explain, with ADR-0020's resend on every
    heartbeat, why links that queue would fill with copies to a crashed
    follower, and what the model therefore cannot show (a heartbeat delayed
    behind a large message).
104. **Why a follower read is never faster (v1.24):** with two latency levels
    and far at least near, prove `d(c, L) ≤ d(c, F) + d(F, L)` for any three
    distinct nodes, and derive from it, with ADR-0035's formulas, that
    `readers follower` on `abbaa` is never faster per read than `readers
    read-index` under a stable leader. Then derive 48f + 192 and 92f + 416 for
    n1 leading.
105. **The far-8 tie (v1.24):** in `readers-follower-regions-abbaa-far8.trace`,
    find n2's request leaving at t=47 and n1's grant scheduled at t=59; explain
    why n2's `readindex` timer fires first at t=67 (equal ticks run in
    insertion order) and why a minimum election timeout of 21 would change the
    outcome.
106. **A stale read that is not a violation (v1.24):** in
    `readers-serializable.trace`, find the second window's reads answered at
    t=53 from index 1 and the write acknowledged at t=48; explain why `Reads`
    marks them stale and why the monitor reports nothing
    (`ReadMode.linearizable()`).
107. **A read held for one heartbeat (v1.25):** in
    `read-back-serializable-seen-regions-abbaa-far8.trace`, find n9's write
    `d=2` applied at index 7 at t=58, its success at t=60, n4's `QueryHeld`
    (seen 7, applied 5) at t=62, n1's heartbeat sent at t=63 with commit 7, and
    the answer at t=65. Derive why a hold at a near home lasts at most `H − n` =
    6 ticks whatever the far latency, and why the same run without `seen` answers
    `d=1` from index 5.
108. **Why a read-index read needs no check (v1.25):** using ADR-0036 item 5 and
    Ongaro's step 3 (p. 73), show that every index a client can have seen was
    committed before it sent its query, and that a confirmed read index fixed
    after the query arrived covers it. Then explain why the monitor still checks
    the rule in every mode, and what `theLinearizableModesRunTheSameWithOrWithoutSeen`
    shows.
109. **Indexes, not values (v1.25):** construct a run in which an at-least-once
    client's earlier write runs again after a later one of the same key, and
    explain why its tracked read then shows the earlier value without breaking
    ADR-0036's rule.
110. **The end of a tick (v1.26):** in `lab-session.trace`, find n1's
    `RaftState` notes at t=23 and t=27, n5's crash at t=110, and the heal at
    t=120, and derive by hand the spans `C1 23-26 L1 27-126` of n1 and
    `L2 71-109 D2 110-149` of n5 and the cut `n1,n2 50-119` in
    `lab-session.axis`. Explain why two notes in one tick make one span change,
    and why the leader at t=71 is n5 though n1 still leads term 1.
111. **What a click back keeps (v1.26):** with `LabControllerTest`'s run (x=1 at
    t=40, n2 crashed at t=60), click back to t=45, then to t=30, then forward to
    t=50 and t=60. Say after each click what the session, the script, and the
    recording ahead are, and why the script is ADR-0010's rewind script, so
    parity needs no new rule.
112. **Why the axis can agree with the view (v1.26):** list where `RaftNode`
    calls `observe`, the three kinds of handling that end without it, and why
    none of them changes a role or a term. Then explain what EXP-0041's H1 would
    show if one did, using the broken builds P1–P3 in its record.

113. **The rule, tick by tick (v1.27):** in `power-loss-writes.trace` (persisting
    first) and `power-loss-writes-later.trace` (answering early), follow the
    third write from the leader's append to its application (t=74 to 86, and
    t=58 to 62). Derive the 12 ticks against 4 from the disk delay and the
    latency, and say which write each follower loses at the cut in the second
    trace and why the cluster then applies another entry at index 4.
114. **The self-count and the self-vote (v1.27):** using §10.2.1 (pp. 141–142)
    and chapter 8 (p. 113), explain why a leader counts itself only for entries
    its disk holds and a candidate its own vote only once synced, why neither
    changes anything with two or more members, and what goes wrong for a server
    alone in its configuration without the second (`DiskTest`'s
    `aLoneCandidateCountsItsOwnVoteOnlyOnceSynced`).
115. **A torn prefix (v1.27):** with `SplitMix64.stream(0, 4, node).nextLong(2)`
    for n2 to n5 (1, 1, 0, 0), derive which followers keep the third write in
    `PowerLossScenarioTest`'s torn run, and why no committed entry is lost there
    although two followers lost it.
116. **Why only two checks halt (v1.27):** name the two checks, show a run
    answering early that reaches each, and explain why catching every failure
    instead would let a missing write pass as a fault of the disk.

117. **A run file, line by line (v1.28):** in `src/test/fixtures/replicate-seed2.run`,
    say what each line is, which call each `run` and control line was, why the
    recovery's line sits after `run t=90` although it takes effect at t=120, and
    why the file holds no message and no drawn value. Then recompute its last line with
    `sha256sum` and say what a changed byte, and a resealed edit, would do.
118. **The given tick (v1.28):** in `ControlLogTest`'s pinger, derive the two
    traces of a heal given at t=0 for t=2 and of the same heal given at t=2;
    then, with `RunCommandsTest`'s clock change at t=63 and crash given for t=64,
    explain why one tick ahead can still matter and what `given_ahead` counts.
119. **Why replay works (v1.28):** using ADR-0001's order and ADR-0007's keyed
    streams, argue by induction over executed events that two networks built the
    same way and given the same calls in the same order record the same trace,
    and name what would break it (a driver that changed a node directly, a
    different build).
120. **Opening a run in the laboratory (v1.28):** explain why `lab FILE.run`
    starts at tick 0 with the rest ahead, why a demo's file is refused there, and
    why Save run gets a function instead of writing the file itself (ADR-0010's
    `ui` rule).

Record what you could and could not explain in the [journal](../07-journal/index.md).
Professor approval of Java 25, dependencies, and AI use is unconfirmed.

[Learning objectives](learning-objectives.md) · [Defense questions](../10-presentation/defense-questions.md)
