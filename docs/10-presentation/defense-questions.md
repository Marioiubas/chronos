---
title: "Design defense questions"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-11-17
tags: [chronos]
---

# Design defense questions

- Why use one event loop for a distributed-system simulation?
- What exactly is deterministic, and what can make a callback nondeterministic?
- Why does a priority queue need an insertion-sequence tie breaker?
- Why use `SimTime` rather than a mutable time field in every event?
- Why does `SimulationClock` expose no setter?
- What changes if an action schedules another action at its current tick?
- Why is budget exhaustion recoverable while callback failure freezes a run?
- Why does the scheduler catch `Throwable`, and why is that not "swallowing" errors?
- How do you know your tests would fail if the budget check had an off-by-one?
- Why does this design use composition instead of inheriting from `PriorityQueue`?
- Where is polymorphism visible without a large class hierarchy?
- What is the difference between reproducible rerun, replay, and true time travel?
- Why does `SimulatedNetwork` contain a scheduler instead of extending it?
- What can a node do with its `NodeContext`, and what is it deliberately unable to do?
- Why is `TraceEvent` sealed while `MessageBody` is open?
- Why is latency at least one tick? What would latency zero allow?
- Why does n3 receive the rumor via n2 before the direct copy from n1?
- Why are `HashMap` and `HashSet` banned from the simulation packages?
- Why does every link get its own random stream instead of sharing one?
- Why write SplitMix64 yourself instead of using `java.util.Random`?
- What does a golden-master fixture prove, and what does it not prove?
- Why is the Raft role an enum field instead of a class hierarchy?
- How does a timer get "cancelled" when the scheduler has no cancel operation?
- Why does a candidate refuse other candidates' votes in its own term?
- Why must the invariant monitor be tested with traces that contain violations?
- Which of your election results are safety evidence and which are liveness observations?
- Why can the two-node side of a 2/3 split never commit, even with a leader?
- Why may a leader commit an entry from an earlier term only underneath one from
  its own term?
- Why does a new leader append a no-op entry?
- Which fields survive a crash, which are reset, and why is `commitIndex` volatile?
- Why can a delayed or duplicated AppendEntries never erase an entry?
- Why did the healed minority depose a working leader, and what would PreVote change?
- What exactly does a voter check before granting a pre-vote, and why does
  answering change nothing, not even its timer?
- Why is a pre-candidate a new role and not a flag on a follower?
- Why does PreVote help against message loss (EXP-0014) and not only against
  partitions?
- What does PreVote cost, and why can it make a three-node majority slower to
  elect (EXP-0013)?
- Why is PreVote opt-in, and how do the experiments prove that "off" changed
  nothing?
- EXP-0013's first attempt aborted. What happened, what changed, and why is that
  recorded instead of hidden?
- What problem does PreVote *not* solve that CheckQuorum would?
- What does a leader with CheckQuorum count, how often, and why does a refused
  AppendEntries reply still count?
- Why can a cut-off leader still lose up to three commands with CheckQuorum,
  and why never the fourth (EXP-0015)?
- Why did CheckQuorum *alone* create a disruptive rejoin that was not there
  before, and why does PreVote remove it?
- Why did CheckQuorum need a new monitor check ("a node leads a term at most
  once") that earlier versions did not?
- EXP-0015's H5 failed in one pair of 40. What happened, and why is that
  reported as "not supported" instead of being explained away?
- Why is CheckQuorum free at 100‰ loss but not at 300‰ (EXP-0016)?
- What does "available" mean in the timeline, and what can it not see?
- Why are time metrics in a separate table instead of new columns in the run
  table?
- Why is a timeline computed from the finished trace instead of sampled while
  the run happens?
- How did you check that the timeline measures what it claims (golden master,
  EXP-0011's replays)?
- EXP-0017's seed 14 shows 0 unavailable ticks. Why is that an edge of the
  definition and not a fact about availability?
- Why do the four cluster columns appear only in plans with `cluster` lines?
  What would have broken otherwise?
- Why does a partition demo refuse four nodes, and why does the runner check
  every cluster before the first run?
- "PreVote stops all churn under loss" (EXP-0014): why is that a property of
  heartbeat 8 out of a 20-tick timeout, not of PreVote alone (EXP-0019)?
- Why does CheckQuorum cost almost nothing at heartbeat 4 and almost undo
  PreVote at heartbeat 12? What does that suggest for choosing a heartbeat?
- Why did H6 (three nodes pay more for CheckQuorum than seven) pass only
  narrowly, and what would make the answer firmer?
- Why is the client a node on the network rather than scenario input? Which
  failure could not happen otherwise?
- Why does only the leader that appended an entry answer its client? What would
  change if any leader answered on apply?
- Why are duplicates filtered when an entry is applied, not when a request
  arrives?
- Why are sessions volatile, and how can servers still agree on them?
- EXP-0020's H3 and H4 failed. What did the pre-registration miss, and why is it
  reported instead of being redefined?
- Why is the latency a field of a `cluster` line and not of a `conditions` line?
  What would crossing latencies with clusters have cost EXP-0021?
- Why must every cluster line of a plan name a latency, or none? Why is that
  checked by the plan and not by the line?
- EXP-0021 doubled every length and ran twice as long. Why is that the same
  cluster in another time unit, and what two details keep it from being exact?
- Why does latency delay elections but not change how often CheckQuorum steps
  down?
- H2's tolerances are three standard errors taken from EXP-0019. Why were they
  fixed before the run, and what would a failure at that size have meant?
- Why does the `client` demo need at least two ticks of latency, and why was the
  demo not changed to work on one?
- Why can a leader serve a stale read? What does ReadIndex check, step by step,
  and why must it wait for a commit in its own term?
- Why does a heartbeat reply need to echo a probe round? What could go wrong
  with jitter if any reply after the read counted?
- Why are reads never logged, and why do they need no session?
- What makes a read stale in `Reads`, and why is a write acknowledged at the
  read's own first tick not counted?
- Why did CheckQuorum prevent every stale read in EXP-0022, and why is that a
  weaker guarantee than ReadIndex's?
- EXP-0022's H2 failed in one run of 120. What happened, and what did EXP-0020
  already teach about deadlines?
- What are the three steps of a leadership transfer, and why must the leader
  stop accepting client requests during it?
- Why does the target skip PreVote, and why does an ordinary vote request still
  work while followers hear the old leader?
- What happens if `TimeoutNow` is lost, and why is it not sent again?
- Why is a transfer not a new role of `RaftNode`?
- EXP-0023: why did a lost target cost more than a crash, although the
  dissertation's text suggests the same cost?
- Why may a server snapshot only applied entries, and what must a snapshot
  contain besides the values for exactly-once execution to survive it?
- When does a leader send `InstallSnapshot` instead of `AppendEntries`, and why
  may a follower keep the entries after the snapshot?
- Why do indexes stay absolute after compaction?
- How does the monitor check exactly-once execution for a server that never
  applied the entries its snapshot covers?
- EXP-0024: compaction cut the entries carried to a third, yet the messages
  were as many. Why, and what would real message sizes change?
- Why do single-server membership changes stay the default when joint
  consensus can do any change in one step? What does each cost, and what did
  the dissertation recommend?
- Who appends C_new, and why must a leader that inherited C_old,new append it
  too, although the change was not its own?
- What did the v1.21 plan find while writing its safety argument (b.5), and
  why is a change refused while the leader's own configuration entry is
  uncommitted, but only waits for an earlier term's?
- Why does a transfer wait for the leader's own configuration entry to
  commit, although a transfer at that moment would be safe?
- What happens when a majority of C_new fails after C_old,new is appended,
  and why can no change undo it?
- Why does a candidate in C_old,new need two majorities, and which tests fail
  if one of the five places that count a majority counted C_new alone?
- Why does a server caught up ahead have no deadline, and why is it forgotten
  when the leader changes?
- Why does an automatic transfer choose its target once, when the leader
  accepts the request, and not again before `TimeoutNow`?
- Why does the leader rank members by their match index and not by their next
  index, as hashicorp/raft does?
- What does "available" mean for an automatic transfer, and what can the
  leader not see with it (a server that fails just after its latest reply; a
  leadership's first round trip)?
- Why did the §4.2.3 rule need no new code in v1.22, and what does EXP-0037
  measure about it?
- Why does EXP-0023's scenario show almost no difference between a named and
  a chosen target, and where does the choice matter?
- With servers in regions, why was a follower read at a near server slower
  than a read at the leader, and what does a serializable read at the home
  server buy and give up (ADR-0035, EXP-0039)?
- Why must a server persist before it answers? Construct a run in which a
  server that answers early grants a second vote in one term after a power
  loss, and say what persisting first changes (ADR-0038, EXP-0042).
- EXP-0042's H5 was not supported: what bound did it predict, why was one seed
  3 ticks under it, and why is reporting that better than widening the bound
  after the run?
- Why are message sizes counted in records and not bytes, and why do links
  not queue? What can the model not show because of that (a heartbeat delayed
  behind a large message), and why is the delay rounded down?
- Why can an `AppendEntries` anchored at the snapshot never install a wrong
  state, and what is the worst it costs when the leader's guess is wrong?
- Why does a chunked transfer keep its snapshot once the follower holds part
  of it, and what can go wrong when compaction is faster than the transfer?
- Why does a learner's progress in chunks count only past its high-water mark?
- Why can a follower read never be faster than the same read at a stable
  leader, even when the follower is near and the leader far? (The triangle
  inequality: with two latency levels, `d(c, L) ≤ d(c, F) + d(F, L)`, and a
  follower read still asks the leader.) Then what can a near server make
  faster, and at what price?
- Why is a stale serializable read not a violation, when a stale follower read
  is? What does the monitor still check for it, and why is that check sound
  whichever role the answering server has?
- Why does far 8 in EXP-0039 sit exactly on the follower's give-up boundary,
  and what decides the tie?
- Why does a read-index or follower read need no check against what its client
  has seen, while a serializable, local, or lease read does? (Every index a
  client can have seen was committed before it sent the query; a read index is
  fixed after the query arrived and confirmed by a round, so it covers it. The
  other three answer from the server's own state at once.)
- Why is ADR-0036's guarantee per client? What would ZooKeeper's `sync()` add
  when client A tells client B about a write, and why does the model offer no
  such channel?
- Does `seen=on` give a client back the value it wrote? (Not always: the
  guarantee is about states, not values; an earlier write of the same key that
  runs again later can overwrite it, and the read then shows the earlier value,
  correctly by the rule.)
- Why can a 3-node majority side stay leaderless longer than a 5-node cluster?
- What does `RaftCluster` do, and why does it have no method that changes a node?
- Why does the laboratory window never see a `RaftNode`, and what enforces that?
- If a user clicks buttons at random wall-clock moments, why is the run still
  reproducible exactly?
- Why do `LabPanel` and `ClusterCanvas` own Swing components instead of
  extending them?
- How is the UI tested without a screen, and what did the Xvfb walkthrough add?
- Why is rewind a re-execution, and what does it cost as runs grow?
- What does a click back on the time axis keep that Rewind 10 drops, and why is
  the script still parity-safe after it (ADR-0037)?
- Why does a run file keep the order of the driver's calls, runs included, and
  not only the ticks its controls take effect? Construct a run in which a
  control given one tick ahead lands on the other side of an event of its tick
  (ADR-0039 item 11: a clock change and a crash given in the same gap).
- Why is a run file a record of a run's inputs, replayed by re-execution, and not
  a log of its events? What would an event log need that the trace does not
  give, and what would it buy (ADR-0039's Alternatives)?
- How do you know the time axis shows what the view showed at every tick, and
  what would it look like if a server changed its term without noting it
  (EXP-0041's H1 and its broken builds)?
- Why is an experiment a plan file (scenarios × conditions × seeds) and not a loop
  in code?
- Why is `Scenario` declared in `experiment` but implemented in `app`? Which
  direction would the dependency point otherwise?
- Why are metrics computed from typed trace events instead of the printed trace?
- What does a dataset's provenance line bind it to, and what can it not detect
  (an uncommitted change, a different JDK, a changed test)?
- Why are the CSV datasets committed but the chart PNGs regenerated?
- Why may `chart` not import `experiment`, and where are summaries turned into
  chart data?
- Why were EXP-0011's hypotheses committed before the first run?
- What does the gap between `final_term` and `leader_terms` count?
- How can `converged` be 0 in a run with no violations, and what would separate
  "still settling" from "diverged"?
- Why do runs execute one after another instead of on a thread pool?
- Which features are absent, and which tests were actually executed?
- Why is at most one leader per term more precise than one global leader forever?
- Why does a successful election not establish log replication correctness?
- What assumptions are needed to make a future liveness claim?

Answer using source, tests, [ADRs](../05-decisions/index.md), and
[learning objectives](../03-java-oop/learning-objectives.md). Questions are prompts
for the student, not a claim that the answers have been mastered.
