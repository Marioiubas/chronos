---
title: "Working glossary"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-11-10
tags: [chronos]
---

# Working glossary

| Term | Meaning in Chronos |
|---|---|
| Logical tick | Unit of simulated time; still dimensionless in v0.2 |
| Virtual node | A `NodeId` plus its own `NodeBehavior`; no thread, socket, or shared state |
| Topology | Fixed membership and directed links, each with a fixed latency in ticks |
| Latency | Ticks between a send and its delivery on one link; at least 1 in v0.2 |
| Drop | A send on a missing link: recorded as sent, then dropped, never delivered |
| Node context | A node's capability object: identity, time, neighbors, send, valid only in its callbacks |
| Discrete event | Action scheduled at a logical time with deterministic tie order |
| Insertion sequence | Monotonic scheduler-local tie breaker |
| Determinism | Same ordered inputs and deterministic behavior yield the same trace |
| Seed | Initial RNG input; insufficient alone without generator/code/draw order |
| Keyed stream | A SplitMix64 stream derived from the seed plus keys (for example a link's endpoints), independent of other streams |
| Jitter | Seeded extra latency in `[0, maxJitterTicks]` added per delivered message |
| Golden master | A recorded expected output: detects change, but does not by itself prove the output correct |
| Horizon run | Run all events up to a time, then set the clock to it; the stop rule for runs that never idle |
| Timer generation | Number tagging each timer start; firings with an older number are stale and ignored |
| Crash | A node stops at a scheduled time; deliveries to it are dropped as `node-down` until a recovery |
| Election timeout | Randomized follower wait before becoming a candidate; drawn from the node's own stream |
| Heartbeat | An empty AppendEntries a leader sends periodically to suppress elections |
| Scenario | Initial state, configuration, commands, faults, randomness, and stop rule |
| Trace | Ordered observations (`chronos-trace/4` lines since v0.4); comparable across reruns, an output, not a replay log; a run file carries it or its SHA-256 |
| Run file | `chronos-run/1` text (v1.28, ADR-0039): one finished run's inputs as data (the build, how the cluster was built, every call its driver made on the network in order, the end, events, and draws by domain), with the trace or its SHA-256, sealed by the file's SHA-256; replayed by re-execution on the same build |
| Given tick | The tick of the latest run when a control was given (0 before any run); it decides where the control falls among the events of the tick it takes effect, and follows from the order of the calls |
| Replay | Reconstructing a run from recorded deterministic inputs: a lab script (v0.5), a plan's seeded run (v1.0), or a run file (v1.28) |
| Time travel | Restoring an earlier state or reconstructing it; future work beyond basic replay |
| Term | Raft's logical election epoch, distinct from simulation time |
| Quorum | Majority of fixed cluster membership in the initial Raft model |
| Safety | Something invalid never happens under the model |
| Liveness | Useful progress eventually occurs under explicitly stated assumptions |
| Partition | Two sides that cannot reach each other in either direction until a heal (v0.4) |
| Durable state | State retained by the modeled crash/recovery boundary; with a disk (v1.27), only what a sync made stable |
| Recovery | A crashed node restarts with its durable state (term, vote, log); everything else is reset (v0.4). With a disk (v1.27) it restarts from what its disk holds, losing or tearing its unsynced writes (`DiskRestored`) |
| Sync | The moment a server's disk makes every write so far durable: `disk` ticks of its own clock after its first write since the last sync, a timer named `sync` (ADR-0038) |
| Unsynced write | A change to the term and vote, the log, or the snapshot made in memory and written, but not yet covered by a sync; a crash loses it (ADR-0038) |
| Torn write | A crash that keeps a prefix of the unsynced writes, its length drawn from the server's disk stream, rather than none (`torn=on`, ADR-0038); writes tear between records, never inside one |
| Persist first / persist later | Whether a server sends nothing while it has unsynced writes, and counts itself and its own vote only once synced (`persist=first`, Figure 3.1's rule, the default with a disk), or answers at once (`persist=later`, the hazard; ADR-0038) |
| Halt | A server answering early that meets one of two states Raft rules out ("Two leaders in term", "Refusing to truncate committed entry") stops for the rest of the run (`Halted`); a violation (ADR-0038) |
| Group commit | One sync covers every write made before it completes, however many (ADR-0038) |
| Client command | A `ClientCommand` handed to a node as scenario input; only a leader accepts it, others reject it visibly |
| Consistency check | A follower accepts AppendEntries only if its log has an entry at `prevLogIndex` with `prevLogTerm` |
| Commit index | Highest log index known to be stored on a majority with a current-term entry at or above it; volatile |
| Applied | A committed entry handed to the state machine, strictly in index order (`EntryApplied`) |
| No-op entry | The `noop` command a new leader appends so earlier-term entries can commit underneath it |
| Delivery-time rule | Whether a message arrives is decided when it would arrive: a crashed or cut-off destination drops it then |
| Lab session | An interactive Raft run whose controls apply at the current tick and are recorded (v0.5) |
| Lab script | `chronos-lab/1` text: setup header, one control per line with its tick, an end tick; replays the identical trace |
| Headless parity | The window and the command line produce the same trace from the same script |
| Rewind | Re-execution from tick 0 with the recorded controls up to a tick; Rewind 10 drops the later controls (a new branch), while a click back on the time axis keeps them as the recording ahead (v1.26, ADR-0037) |
| Time axis | The laboratory's history of a run under the cluster canvas (v1.26, ADR-0037): each server's status and term at the end of every tick, the partitions, the actions, and marks for a closed list of notes, read from the trace; a click on it moves the run to a tick |
| Span | A maximal run of ticks at whose end a server had one status and term, for example `L1 27-126`; the time axis's lanes are made of spans |
| Recording ahead | The run a click back on the time axis left behind, drawn faded beyond the current tick; steps and clicks ahead re-execute its actions until its end, and a control, Rewind 10, or Reset drops it (ADR-0037) |
| Read model / view | Immutable records (`ClusterView`, `NodeView`) the window draws; never simulation objects |
| Event Dispatch Thread | Swing's single UI thread; all lab work runs on it, so the session has one writer |
| Disruptive rejoin | A node that was cut off returns with a higher term and deposes a working leader; opt-in PreVote prevents it (v1.1, EXP-0013) |
| PreVote | An election phase in which a node asks whether a majority would vote for it before it raises its term (Ongaro 2014, section 9.6; ADR-0012) |
| CheckQuorum | A leader steps down in its own term when no majority has answered it within an election timeout (Ongaro 2014, section 6.2; ADR-0013, opt-in since v1.2) |
| Stale leader | A node that still believes it leads but can no longer reach a majority, so it accepts commands it can never commit; CheckQuorum bounds how long this lasts (EXP-0015, EXP-0017) |
| Available (timeline) | At the end of a tick, some up leader's side holds a majority of all members and nobody there has a higher term: a command could commit now. It does not see message loss (ADR-0014) |
| Timeline | A run's state at the end of every tick, replayed from its typed trace; the source of the series and time metrics (v1.3, ADR-0014) |
| Cluster (plan) | A `cluster nodes=N timeout=MIN-MAX heartbeat=H` line: every scenario of the plan also runs on that many members with that timing, keeping its own latency and options (v1.4, ADR-0015); an optional `latency=L` sets every link's latency too, in all lines of a plan or none (v1.6, ADR-0017) |
| Stale read | A read that misses a write whose client heard it completed before the read began (ADR-0018); a cut-off leader serving `LOCAL` reads can produce one |
| ReadIndex | Ongaro's linearizable read (2014, §6.4): after a commit in its term, the leader notes its commit index, confirms by a majority's echo of a heartbeat round that it still leads, and answers from its applied state |
| Probe round | The number a leader puts on its heartbeats while reads wait, echoed in the replies, so it knows a reply answers a heartbeat sent after the read arrived |
| Leadership transfer | Ongaro's extension (2014, §3.10): a leader stops accepting client requests, catches a chosen follower up, and tells it to start an election at once, so a planned step-down costs a vote round instead of an election timeout (ADR-0019) |
| TimeoutNow | The message a transferring leader sends its caught-up target; it has the same effect as the target's election timer firing |
| Lost target | A transfer's target that is down; the transfer can only abort, after the minimum election timeout |
| Automatic transfer | A transfer whose target the leader chooses itself, once, when it accepts the request (`AutoTransfer`, v1.22, ADR-0033): the most caught-up member it heard from lately; then a named transfer to it |
| Heard from lately | Of a member, at its leader: the leader received an `AppendReply` of its own term from it (a refusal counts) within the minimum election timeout of its own clock, or, for a member not heard from yet in this leadership, the leader was elected within it (ADR-0033) |
| Most caught-up member | Among the members heard from lately other than the leader, the one with the highest match index, ties to the first after the leader in server order, wrapping around (ADR-0033) |
| Snapshot | A server's state machine at a log index: the key-value state, the client sessions, and how many commands ran, with the index and term it covers; it replaces every entry up to that index (Ongaro 2014, chapter 5; ADR-0020) |
| Log compaction | Discarding applied entries that a snapshot covers, so the log stays short; in Chronos, once a server has applied `snapshot=N` entries since its last snapshot |
| InstallSnapshot | The message a leader sends a peer whose next entry it has already discarded; the peer keeps a matching suffix or discards its log, and loads the snapshot |
| Record (message size) | The unit of a message's size since v1.23 (ADR-0034): a log entry, or one key, client, or registered session of a snapshot; a header is not a record |
| Bandwidth | Since v1.23, the records a link carries per tick (`bandwidth=B`, the same on every link): a message of `p` records arrives `floor(p / B)` ticks later; links do not queue |
| Chunk | A part of a snapshot sent in one `InstallSnapshot` (`chunk=C` records, v1.23; Figure 5.3's offset and done); the follower answers with a `SnapshotReply` saying how many records it holds |
| Anchored AppendEntries | Since v1.23 (`anchor=on`), an `AppendEntries` whose `prevLogIndex` is the leader's snapshot index, sent instead of the snapshot to a follower one reply behind; its consistency check decides (§5.1: the snapshot's index and term "anchor" the log) |
| Timing ratio | A timing value divided by the minimum election timeout, such as heartbeats per timeout or latency per timeout. EXP-0021 found that results under loss follow these ratios, not the tick unit |
| Session (client) | A server's record of which sequence numbers it has executed for each client; a request already in it is applied but not executed again (Ongaro 2014, section 6.3; ADR-0016) |
| At-least-once / exactly-once | A client that retries with a new sequence number can have a command run twice (at-least-once); one that reuses the number lets the sessions filter the repeat (exactly-once). An at-most-once client never retries and may lose commands |
| Settled tick | The first tick from which the same leader (node and term) stays available until the end of the run; missing if none is available at the end |
| Pre-candidate | The role of a node collecting pre-votes: same term, same vote, no known leader (`PRE_CANDIDATE`) |
| Lease rule | A voter refuses a pre-vote while it has heard from a leader within the minimum election timeout |
| Proposed term | The term a pre-vote asks about (current + 1); nobody holds it, so no node adopts it |
| Experiment plan | `chronos-experiment/1` text: scenarios × conditions lines × seeds, plus the metrics to chart; each run is a fresh cluster (v1.0) |
| Metric | A whole-number measurement of one finished run, in counts or ticks, computed from the typed trace; may be explicitly missing |
| Run table / summary | One CSV row per run; one row per scenario and conditions with n, mean, minimum, and maximum of every metric |
| Provenance line | The first line of a result file: experiment, run count, commit, source digest, Java version |
| Source digest | SHA-256 over the paths and bytes of `src/main/java`; identifies the code even in an uncommitted tree |
| Dataset | A committed run table and summary under `docs/06-experiments/data/`, regenerable byte for byte at its revision |
| Pre-registration | Committing an experiment's hypotheses and plan before the first run (EXP-0011) |
| Converged (metric) | 1 when every node ends with the same, fully applied log at the horizon; a snapshot, so it can be 0 mid-election |
| Learner (non-voting server) | A server a leader replicates to that is in no configuration, so it counts in no majority: the server an addition catches up (Ongaro 2014, §4.2.1; ADR-0021), the new servers of a joint change, or a server caught up ahead (ADR-0032) |
| Joint consensus | Ongaro's first way to change the membership (2014, §4.3): the leader moves the cluster through C_old,new, where every decision needs a majority of the old configuration and a majority of the new one, and then to C_new; in Chronos an opt-in input, `JointChange` (ADR-0032) |
| C_old,new | The joint configuration: C_old as its outgoing half, C_new as its incoming half; its members are both, and a majority is a majority of each. Printed `n1,n2,n3->n1,n4,n5` |
| Catch-up ahead | A leader replicating to a server before any change for it starts (`CatchUp`, ADR-0032): no rounds and no deadline; a later addition keeps what the server holds; it ends when the server becomes a member or the leader stops leading |

[Engine contract](../02-architecture/deterministic-engine.md) ·
[System model](../04-distributed-systems/system-model.md)
