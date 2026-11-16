# Chronos

A **pure Java, JDK-only** distributed-systems simulation laboratory for learning
object-oriented design, consensus, and fault tolerance through reproducible experiments.

**Current state: v1.9 complete** (snapshots and log compaction, after leadership
transfer, read-only queries with several clients, latency in cluster lines, client retries with
deduplication, cluster size and Raft timing in plans, time-series metrics,
opt-in PreVote and CheckQuorum, the v1.0 experiment runner, charts, and
presentation materials). v1.10 and v1.11 are committed next. Five virtual nodes exchange
immutable messages over a fixed topology inside one deterministic event scheduler.
Per-link latency is fixed, or varied with seeded jitter and loss (SplitMix64 keyed
streams). On top of that, five Raft nodes:
- elect a leader and keep it with heartbeats;
- replicate client commands and commit them only through a majority;
- recover from crashes with their durable state;
- handle partitions; in every tested run, a minority never committed.
- optionally run a PreVote phase first (`prevote=on`), so that a node that was
  cut off cannot depose a working leader when it returns;
- optionally let a leader step down when no majority has answered it for an
  election timeout (`checkquorum=on`), so that a cut-off leader refuses commands
  instead of silently losing them;
- serve clients that run on their own node and retry: with the same sequence
  number on a retry, per-client sessions make each command run exactly once
  (`client exactly-once`); with a new number, a retried command can run twice
  (`client at-least-once`);
- answer clients' reads: at once from a leader's own state (`local`), which a
  cut-off leader can serve stale, or after confirming its leadership with a
  majority (`read-index`, Ongaro's ReadIndex), which never is
  (`stale-read local|read-index`);
- hand leadership over before maintenance: the leader stops taking client
  operations, catches a chosen follower up, and tells it to start an election
  at once (Ongaro's leadership transfer), so a planned step-down costs a vote
  round instead of an election timeout (`handover transfer|crash|lost-target`);
- optionally compact their logs into snapshots of the key-value state and the
  client sessions (`snapshot=N`), and send a snapshot to a server too far
  behind instead of every entry it missed (`catch-up`).

Invariant monitors check every run, and the same seed always prints the same
trace. A Swing/AWT laboratory window lets you step, play, crash, partition,
send commands, and ask the leader to transfer its leadership. Every control is recorded as a script that replays to the identical
trace from the command line.

An experiment runner executes plans (scenarios × clusters × network conditions ×
seeds); a plan may run the demos on other cluster sizes, timings, and link
latencies. It
writes per-run and summary CSV tables, each bound to the commit and a digest of
the sources, and draws bar charts. On request it also follows each run over
time: whether a leader that could commit existed at every tick, and how long
stale leaders lasted. Those results go into timeline and series tables and line
charts. The committed datasets regenerate byte for byte:
- [EXP-0002](docs/06-experiments/EXP-0002-majority-partition.md) and
  [EXP-0011](docs/06-experiments/EXP-0011-loss-and-elections.md);
- the PreVote and CheckQuorum comparisons, EXP-0013 to EXP-0016;
- the time-series measurements, EXP-0017 and EXP-0018;
- heartbeat and cluster size under loss, EXP-0019;
- client retries with and without deduplication, EXP-0020;
- the window's length against the ratios of heartbeat and latency, EXP-0021;
- stale reads and ReadIndex, EXP-0022;
- leadership transfer before maintenance, EXP-0023;
- snapshots for a server that recovers far behind, EXP-0024.

Finite seeded runs are evidence, not proof, and ticks are not seconds.

Application code, tests, build/packaging, the architecture check, and the vault
checker use only the Java standard library. No external build system, library, test
framework, or scripting runtime is required. Source and tests target Java 25
without preview features.

## Build, test, and run

Install a full JDK 25 (or newer), make its `java` command available, and run these
commands from the repository root. The same Java commands work on macOS, Linux,
and Windows; only the configured JDK is required.

```sh
java -version
java tools/Chronos.java verify
java -jar build/chronos.jar
java -jar build/chronos.jar flood seed=42 jitter=3 loss=150
java -jar build/chronos.jar raft
java -jar build/chronos.jar replicate
java -jar build/chronos.jar partition minority-leader
java -jar build/chronos.jar partition majority-leader prevote=on
java -jar build/chronos.jar stale-leader prevote=on checkquorum=on
java -jar build/chronos.jar handover transfer
java -jar build/chronos.jar catch-up snapshot=8
java -jar build/chronos.jar power-loss writes persist=later
java -jar build/chronos.jar ordering
java -jar build/chronos.jar lab
java -jar build/chronos.jar script src/test/fixtures/lab-session.script
java -jar build/chronos.jar render src/test/fixtures/lab-session.script build/lab.png
java -jar build/chronos.jar record src/test/fixtures/lab-session.script build/lab-session.run
java -jar build/chronos.jar replay src/test/fixtures/replicate-seed2.run
java -jar build/chronos.jar experiment docs/06-experiments/data/exp-0011.plan
java -jar build/chronos.jar report docs/06-experiments/data/exp-0011.plan build/report
```

`verify`:
- compiles the sources with compiler warnings treated as errors;
- packages a standalone JAR (with the commit and source digest in its manifest)
  and runs the dependency-free tests;
- checks architecture rules and vault links/metadata;
- runs every demo and a smoke experiment twice and compares each with a committed
  fixture.

It does not download anything or contact a dependency registry. Other tasks:

```sh
java tools/Chronos.java build
java tools/Chronos.java test
java tools/Chronos.java run
java tools/Chronos.java check-architecture
java tools/Chronos.java check-docs
java tools/Chronos.java clean
```

The small [Java utility](tools/Chronos.java) uses the JDK compiler and JAR APIs.
The application itself runs normally with `java -jar`. Generated classes, the JAR,
the test report, and demo traces stay under ignored `build/`.

Default output: node n1 floods a rumor across five nodes. Shown abbreviated; the
full expected trace is [src/test/fixtures/flood-once.trace](src/test/fixtures/flood-once.trace).

```text
# chronos-trace/4 scenario=flood-once nodes=5 links=12 rng=splitmix64 seed=0 jitter=0 loss=0
t=0 SENT #1 n1->n2 Rumor[text=hello, hops=1]
t=0 SENT #2 n1->n3 Rumor[text=hello, hops=1]
t=1 DELIVERED #1 n1->n2 Rumor[text=hello, hops=1]
...
t=7 DELIVERED #5 n3->n1 Rumor[text=hello, hops=3]
# idle t=7 events=13 sent=8 delivered=8 dropped=0 timers=0 notes=0 inputs=0 faults=0 draws=0
```

With `seed=42 jitter=3 loss=150`, two forwarded copies are lost and the rumor never
reaches n4 or n5 ([fixture](src/test/fixtures/flood-seeded.trace)).

`java -jar build/chronos.jar raft` elects a leader among five Raft nodes, crashes it
at t=80, and re-elects ([fixture](src/test/fixtures/raft.trace), 351 lines):

```text
t=23 TIMER n1 election
t=23 SENT #1 n1->n2 RequestVote[term=1, lastLogIndex=0, lastLogTerm=0]
...
t=27 NOTE n1 RaftState[term=1, role=LEADER, votedFor=n1, leader=n1]
...
t=80 CRASH n1
...
t=104 NOTE n2 RaftState[term=2, role=LEADER, votedFor=n2, leader=n2]
...
# raft crash=n1@80 leaders=term1:n1,term2:n2 invariants=ok
```

`java -jar build/chronos.jar partition minority-leader` cuts the leader n1 and one
follower off from the other three at t=80
([fixture](src/test/fixtures/partition-minority-leader.trace)). n1 accepts a
command it can never commit. The other three elect n4, commit their own command,
and after the heal at t=170 everyone converges on n4's log:

```text
t=90 NOTE n1 EntryAppended[index=2, term=1, command=a=1]
...
t=150 NOTE n2 CommandRejected[command=c=3, leaderHint=n1]
...
t=170 HEAL
...
# node n1 up term=2 role=FOLLOWER commit=3 applied=3 log=1:noop,2:noop,2:b=2
```

`replicate` sends three commands while a follower crashes and recovers; it then
catches up ([fixture](src/test/fixtures/replicate.trace)). The 80-run partition
sweep is in [EXP-0002](docs/06-experiments/EXP-0002-majority-partition.md).

With `prevote=on` (v1.1, [ADR-0012](docs/05-decisions/0012-prevote.md)), the
nodes cut off by `partition majority-leader` never raise their term. After the
heal, the leader's heartbeat returns them to follower in the same term, so the
first leader is the only one
([fixture](src/test/fixtures/partition-majority-leader-prevote.trace)):

```text
t=110 NOTE n2 RaftState[term=1, role=PRE_CANDIDATE, votedFor=n1, leader=null]
...
t=177 NOTE n2 RaftState[term=1, role=FOLLOWER, votedFor=n1, leader=n1]
...
# partition placement=majority-leader old-leader=n1 minority=n2,n3 ... leaders=term1:n1 converged=yes invariants=ok
```

[EXP-0013](docs/06-experiments/EXP-0013-prevote-partition.md) and
[EXP-0014](docs/06-experiments/EXP-0014-prevote-loss.md) compare 460 runs with
and without PreVote.

`stale-leader` (v1.2, [ADR-0013](docs/05-decisions/0013-checkquorum.md))
proceeds as follows:
- at t=80 it cuts the leader off alone;
- a client sends that leader a command every 10 ticks, and the other side
  receives one at t=150;
- the network heals at t=170.

With `checkquorum=on`, the cut-off leader hears from no majority, steps down in
its term at t=111, and refuses the commands that follow. With `prevote=on` as
well, it keeps its term until the heal
([fixture](src/test/fixtures/stale-leader-prevote-checkquorum.trace)):

```text
t=111 TIMER n1 quorum
t=111 NOTE n1 RaftState[term=1, role=FOLLOWER, votedFor=n1, leader=null]
t=120 NOTE n1 CommandRejected[command=x=4, leaderHint=null]
...
t=149 NOTE n1 RaftState[term=1, role=PRE_CANDIDATE, votedFor=n1, leader=null]
...
# stale-leader old-leader=n1 ... outcome=x=1:lost,x=2:lost,x=3:lost,x=4:rejected,... leaders=term1:n1,term2:n4 converged=yes invariants=ok
```

Without CheckQuorum, all eight commands are accepted and lost.
[EXP-0015](docs/06-experiments/EXP-0015-checkquorum-stale-leader.md) and
[EXP-0016](docs/06-experiments/EXP-0016-checkquorum-loss.md) measure the benefit
and the costs in 840 runs.

`catch-up` (v1.9, [ADR-0020](docs/05-decisions/0020-snapshots-and-log-compaction.md))
crashes a follower at t=60 while a writer cycles over four keys, and recovers it
240 ticks later. Without snapshots the leader resends every entry it missed,
881 entries in all, most of them while it was down. With `snapshot=8` every
server compacts every eight applied entries, and the recovered server installs
the leader's snapshot instead
([fixture](src/test/fixtures/catch-up-snapshot8.trace)):

```text
t=301 DELIVERED #583 n1->n2 InstallSnapshot[term=1, snapshot=Snapshot[index=24, term=1, values={a=21, b=22, c=23, d=20}, sessions={n6:1-23}, executed=24]]
t=301 NOTE n2 SnapshotInstalled[index=24, term=1]
...
# catch-up leader=n1 crash=n2@60 recover=n2@300 snapshots-taken=17 installed=n2@301:24 entries-sent=282 max-log=5 writes=36/36 leaders=term1:n1 converged=yes invariants=ok
```

[EXP-0024](docs/06-experiments/EXP-0024-snapshots-catch-up.md) compares five
thresholds in 1500 runs.

`power-loss` (v1.27, [ADR-0038](docs/05-decisions/0038-disks-and-lost-writes.md))
gives every server a disk whose writes become durable only at a sync, 4 ticks
after the first unsynced write, and cuts every server's power at once, one tick
after the leader applies the third write (`writes`) or one tick after the first
leader is observed (`election`), for 20 ticks. Persisting first, the default, a
server sends nothing while it has unsynced writes, and nothing acknowledged is
lost. With `persist=later` servers answer at once: the followers acknowledge the
third write and lose it at the cut, and the next leader's no-op takes its index
([fixture](src/test/fixtures/power-loss-writes-later.trace)):

```text
t=62 TIMER n1 sync
...
t=62 NOTE n1 EntryApplied[index=4, term=1, command=x=3, request=n6#3, duplicate=false]
...
t=63 CRASH n1
...
t=83 NOTE n2 DiskRestored[kept=0, lost=1, term=1, vote=n1, lastIndex=3]
...
# power-loss variant=writes disk=4 persist=later off=63 on=83 lost=n2:1,n3:1,n4:1,n5:1 acknowledged=6 ... leaders=term1:n1,term2:n3 converged=yes invariants=7-violations
```

[EXP-0042](docs/06-experiments/EXP-0042-disks-and-lost-writes.md) registers
9000 runs at three disk delays, with and without the rule.

`java -jar build/chronos.jar lab` opens the laboratory window (it needs a display):
- nodes are colored by role, and messages travel along the links;
- the inspector shows the selected node's log, and its snapshot when it has one
  (v1.9);
- the toolbar has Step, Play, Rewind, Crash, Recover, Partition, Heal,
  Transfer here (v1.8), and Send.

Its Script tab shows the run as `chronos-lab/1` text, for example
[src/test/fixtures/lab-session.script](src/test/fixtures/lab-session.script).
`script FILE` replays such a script headlessly, and `render FILE PNG` paints the
window's end state into an image without a display.

A run can be kept as a file (v1.28,
[ADR-0039](docs/05-decisions/0039-replayable-runs-from-files.md)): a
`chronos-run/1` file holds how the cluster was built and every call its driver
made on the network, in order (the runs to a tick and the controls between
them), with the trace or its SHA-256, and ends with the SHA-256 of everything
before it. `record SCRIPT FILE.run` writes a script's run, `record PLAN DIR` each
run of a plan (with `scenario=NAME` and `seed=N` to choose), and `replay` builds
the run again from the file's data alone, with no scenario code, and compares
([fixture](src/test/fixtures/replicate-seed2.run), the `replicate` demo's run at
seed 2):

```text
run t=90
t=90 command n2 x=3
t=120 recover n1
run t=200
end t=200 events=322
draws link=0 node=107 clock=0 disk=0
digest lines=482 sha256=cc09cd0c3bbec29be05e296d87f55526f64cea8d3bf9ed6e67e82a5522dd137b
...
# replay match: 482 trace lines, sha256 cc09cd0c...; written by a build that cannot be compared (sources unknown)
```

The recovery was given at t=90 for t=120; replayed at its own tick it would come
after events of that tick that were queued later, so the file keeps the order of
the calls. `lab out=FILE` adds Save run to the window, and `lab FILE.run` opens a
run the laboratory wrote at tick 0 with the rest ahead.
[EXP-0043](docs/06-experiments/EXP-0043-replayable-runs.md) registers the replay
of every run behind every committed dataset.

`java -jar build/chronos.jar experiment PLAN` runs a `chronos-experiment/1` plan
and prints one CSV row per run, for example
[docs/06-experiments/data/exp-0011.plan](docs/06-experiments/data/exp-0011.plan),
which has 150 runs at five loss levels. `report PLAN DIR` also writes the
summary and one PNG bar chart per `chart` line. A plan with `series` lines
(v1.3, [ADR-0014](docs/05-decisions/0014-time-series-metrics.md)) also gets:
- a timeline table, with per run the ticks without an available leader, the
  ticks with a stale leader, and the tick it settled;
- a series table, sampled every 10 ticks;
- a summary of the timeline table (v1.4);
- one line chart per series and per set of conditions.

A plan with `cluster nodes=N timeout=MIN-MAX heartbeat=H` lines (v1.4,
[ADR-0015](docs/05-decisions/0015-cluster-shapes-in-plans.md)) runs every
scenario on every listed cluster. Its tables gain four columns (`nodes`,
`timeout_min`, `timeout_max`, `heartbeat`), and each chart is drawn once per
cluster. The partition demos need at least five nodes, the other demos three. A plan
with a `metrics clients` line (v1.5,
[ADR-0016](docs/05-decisions/0016-client-retries-and-deduplication.md)) adds five
client columns: commands, requests, acknowledged, executed, and duplicate
executions. A cluster line may end with `latency=L` (v1.6,
[ADR-0017](docs/05-decisions/0017-latency-in-cluster-lines.md)), in every line
of a plan or in none; the tables then gain a `latency` column. A `metrics reads`
line (v1.7, [ADR-0018](docs/05-decisions/0018-read-only-queries.md)) adds three
read columns: reads answered, stale reads, and read ticks. A `metrics transfers`
line (v1.8, [ADR-0019](docs/05-decisions/0019-leadership-transfer.md)) adds four
transfer columns: started, completed, aborted, and the ticks completed transfers
took. A cluster line may end with `snapshot=N` (v1.9,
[ADR-0020](docs/05-decisions/0020-snapshots-and-log-compaction.md)), again in
every line or in none, and a `metrics snapshots` line adds five columns:
snapshots taken, sent, and installed, the log entries carried, and the longest
log at the end.

`timeline PLAN` prints the timeline table. Every CSV starts with a provenance
line:

```text
# chronos-results/1 experiment=exp-0011 runs=150 revision=1c19591… sources=f50b41ae… java=25.0.4.1+1-LTS
```

The presentation draft, with its figures and live-demo plan, is in
[docs/10-presentation/](docs/10-presentation/presentation-outline.md).

`java -jar build/chronos.jar ordering` prints the v0.1 scheduler ordering demo:

```text
tick=2 event=earlier
tick=10 event=first-at-ten
tick=10 event=second-at-ten
```

## Project knowledge

- [Vault home](docs/00-home.md): open `docs/` as an Obsidian vault.
- [Current status](docs/01-project/status.md) and [verification evidence](docs/01-project/verification.md).
- [Roadmap](docs/01-project/roadmap.md), the latest decision [ADR-0019](docs/05-decisions/0019-leadership-transfer.md), and the [experiment register](docs/06-experiments/index.md).
- [CLAUDE.md](CLAUDE.md) and [Claude Code initialization prompt](docs/99-claude/initialization-prompt.md).
- [Setup](docs/01-project/setup.md) and [JDK-only decision](docs/05-decisions/0005-jdk-only-project.md).

## Layout

```text
src/main/java/chronos/     core values, scheduler, virtual network, Raft, experiments, laboratory, charts, application
src/test/java/chronos/     Behavioral tests and a minimal explicit Java test runner
src/test/fixtures/         Expected demo traces and a smoke experiment, compared by verify
tools/Chronos.java         JDK-only build, test, packaging, architecture, and docs utility
tools/LabWalkthrough.java  Manual real-window check of the laboratory (needs a display)
docs/                      Obsidian-compatible Markdown knowledge vault
docs/06-experiments/data/  Experiment plans and committed result datasets (CSV)
CLAUDE.md                  Claude Code operating instructions
.github/workflows/         Hosted verification with the JDK only
```

The engine stays independent of UI classes and uses logical time. Prefer composition
and small purposeful interfaces. Document design intent, implementation, and observed
results separately. This is educational simulation software. Original material remains
reserved pending an owner-selected license; see [LICENSE](LICENSE).
