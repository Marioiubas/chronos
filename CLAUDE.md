# Chronos — Claude Code instructions

## Mission and active scope

Build a pure Java distributed-systems simulation laboratory the student can explain.
Done: v0.1 scheduler; v0.2 virtual network (ADR-0006, ADR-0007); v0.3 Raft
elections (ADR-0008); v0.4 Raft replication, recovery, partitions, and client
commands (ADR-0009, EXP-0002, EXP-0009); v0.5 Swing/AWT laboratory with replayable
scripts (ADR-0010, EXP-0010); v1.0 experiment runner, datasets, charts, and draft
presentation (ADR-0011, EXP-0011, EXP-0012); v1.1 opt-in PreVote (ADR-0012,
EXP-0013, EXP-0014); v1.2 opt-in CheckQuorum (ADR-0013, EXP-0015, EXP-0016); v1.3
time-series metrics (ADR-0014, EXP-0017, EXP-0018); v1.4 cluster size and Raft
timing in plans (ADR-0015, EXP-0019); v1.5 client retries with deduplication
(ADR-0016, EXP-0020); v1.6 latency in cluster lines, timing beyond the heartbeat
ratio (ADR-0017, EXP-0021); v1.7 read-only queries with several clients (ADR-0018,
EXP-0022); v1.8 leadership transfer (ADR-0019, EXP-0023); v1.9 snapshots and log
compaction (ADR-0020, EXP-0024); v1.10 membership changes (ADR-0021, EXP-0025);
v1.11 client features (ADR-0022, EXP-0026); v1.12 session expiry (ADR-0023,
EXP-0027); v1.13 lease-based reads with clocks that drift (ADR-0024, EXP-0028);
v1.14 availability under message loss (ADR-0025, EXP-0029); v1.15 membership
controls in the laboratory (ADR-0026, EXP-0030); v1.16 one probe round for many
reads (ADR-0027, EXP-0031); v1.17 FIFO client order as an option (ADR-0028,
EXP-0032); v1.18 clocks, continued (ADR-0029, EXP-0033); v1.19 sessions,
continued (ADR-0030, EXP-0034); v1.20 availability with client load (ADR-0031,
EXP-0035); v1.21 catching up ahead and joint consensus (ADR-0032, EXP-0036);
v1.22 transfers to an automatic target (ADR-0033, EXP-0037); v1.23 message sizes
and chunked snapshots (ADR-0034, EXP-0038); v1.24 per-link latency (servers in
regions) and serializable reads (ADR-0035, EXP-0039); v1.25 reads that follow
what a client has seen (ADR-0036, EXP-0040); v1.26 a time axis in the
laboratory (ADR-0037, EXP-0041); v1.27 disk faults (ADR-0038, EXP-0042); v1.28
replayable runs from files (ADR-0039, EXP-0043); v1.29 ready to defend (ADR-0040:
a core study path, a code map, the presentation refreshed, no new behaviour).
**In progress:** a parallel Rust port in `rust/` (ADR-0041, chosen 2026-12-14; every command by R28, ADR-0044;
then the IntelligenceOS milestones I1–I6 of ADR-0045 and `CHRONOS_STARTUP_INTEGRATION.md`), std
only, each command checked byte for byte against the Java fixtures (`cargo test
--release` in `rust/`); the Java project stays authoritative and unchanged.
Each needs an ADR first. The user has authorized
autonomous progress through the roadmap and pushing the work branch; finish and
verify each milestone before starting the next. Future package descriptions are
plans only.

## Read the vault first

At each session read:
1. `docs/00-home.md` and `docs/01-project/status.md`.
2. `docs/01-project/v0.1-scope.md` and `docs/99-claude/session-handoff.md`.
3. `docs/99-claude/backlog.md`, relevant architecture/OOP notes, and accepted ADRs.
4. `docs/99-claude/workflow.md` for the full development process.

Detailed knowledge belongs in `docs/`; keep this file concise. Historical records
are evidence of earlier configurations, not current tooling instructions.

## Pure Java constraint and architecture

- JDK 25 or newer; compile application/tests for Java 25 without preview features.
- **JDK standard library only** for application, tests, build, packaging, and vault
  checks. Do not add external dependencies, build frameworks, or scripting runtimes.
- `tools/Chronos.java` is the source-launched JDK utility. Tests are explicit Java
  cases with always-active checks; they do not depend on the JVM `-ea` flag.
- The desktop laboratory uses the JDK's Swing/AWT (`ui`), with simulation logic kept
  outside the UI: it sees only the `visualization` read model and runs on the EDT.
- `app` wires components and demos; `core` holds values/contracts; `simulation` owns
  time/order; `network` owns virtual nodes, links, delivery, timers, faults, and traces;
  `consensus` holds Raft and `RaftCluster`; `experiment` holds plans, metrics, and
  the runner; `visualization` holds the headless lab session, scripts, and read
  model; `ui` holds the Swing shell; `chart` draws bar and line charts and sees no other
  chronos package.
  No real sockets or thread-per-node design.
  The engine never imports UI classes; `check-architecture` enforces package rules.
- Logical time is non-negative ticks, ordered by `(time, insertion sequence)`.
  Equal-time events use insertion order. No wall-clock decisions, sleeps, ambient
  randomness, unordered iteration, or uncontrolled concurrency in simulation policy.
- Randomness must be seeded, injected, and recorded with generator identity and draw
  order: use `SplitMix64` keyed streams (ADR-0007), never `java.util.Random` or
  ambient sources. Give each independent consumer its own keyed stream.
- Prefer immutable value records, encapsulated state, composition, and purposeful
  interfaces. Do not add inheritance or layers just to demonstrate OOP.
- Four-space Java indentation; clear names; Javadoc for public behavioral contracts.
  Fail explicitly on invalid state. Do not weaken checks to make failing tests pass.

## Verify

From the repository root, with a full JDK available:

```sh
java tools/Chronos.java verify
```

Individual tasks: `build`, `test`, `run`, `check-architecture`, `check-docs`, `clean`.
The packaged program runs with `java -jar build/chronos.jar` (five-node flood trace),
`java -jar build/chronos.jar flood seed=42 jitter=3 loss=150` (seeded variant),
`java -jar build/chronos.jar raft` (Raft election, leader crash, re-election),
`java -jar build/chronos.jar replicate` (commands, follower crash and recovery),
`java -jar build/chronos.jar partition minority-leader` (or `majority-leader`; EXP-0002),
`java -jar build/chronos.jar stale-leader` (a cut-off leader; ADR-0013; the Raft demos
and `lab` also take `prevote=on` and `checkquorum=on`),
`java -jar build/chronos.jar client exactly-once` (or `at-least-once`, `at-most-once`; a
client on the network retries after a leader crash; ADR-0016),
`java -jar build/chronos.jar stale-read local` (or `read-index`; a reader cut off with
the old leader; ADR-0018),
`java -jar build/chronos.jar handover transfer` (or `crash`, `lost-target`, `auto`,
`down-target`, `down-auto`; a leader going down for maintenance; ADR-0019, ADR-0033; lab
scripts also take `transfer NODE auto`, the inspector's Transfer (auto)),
`java -jar build/chronos.jar catch-up snapshot=8` (a server recovers far behind; without
`snapshot=N` the leader resends every missed entry; the Raft demos and `lab` take
`snapshot=N` too; ADR-0020; `wide=on` gives the state a key per write, and the Raft demos and
`lab` take `bandwidth=B`, records a link carries per tick, `chunk=C`, snapshots sent in chunks
of C records, and `anchor=on`, no snapshot for a follower one reply behind, as in
`java -jar build/chronos.jar catch-up wide=on snapshot=8 chunk=4 bandwidth=2`; ADR-0034),
`java -jar build/chronos.jar membership add` (or `remove`, `remove-leader`, `add-ahead`,
`replace`, `replace-joint`; servers added and removed one at a time, a spare caught up
ahead of its addition, or two members replaced step by step or in one joint change; the
Raft demos and `lab` also take `leasevote=on`; ADR-0021, ADR-0032),
`java -jar build/chronos.jar pipeline 4` (any window; a client with writes in flight;
ADR-0022; `fifo=on` gives the client FIFO order, ADR-0028), `java -jar build/chronos.jar
readers follower` (or `read-index`, or `serializable`; readers at followers, at the leader, or
answered at once by their home server from its own state, possibly stale, ADR-0035; `lab` also takes
`clients=N reads=MODE window=W fifo=on`, and
`spares=N`, servers a membership change can add, ADR-0026; the Raft demos and `lab`
take `batchreads=on`, one probe round for many reads, ADR-0027, and `regions=LETTERS far=TICKS`,
servers in regions 2 ticks apart within one and `far` between two, as in `java -jar build/chronos.jar
readers follower regions=abbaa far=8`, ADR-0035),
`java -jar build/chronos.jar read-back serializable seen=on` (or `read-index`, `follower`, with or
without `seen=on`; four clients that write a key and read it back at the server they sit with, `seen=on`
having each track the highest index it has seen so that a read waits for what its client saw, as in
`java -jar build/chronos.jar read-back serializable seen=on regions=abbaa far=8`; `lab` also takes
`seen=on` with clients; ADR-0036),
`java -jar build/chronos.jar power-loss writes` (or `election`; every server loses power at once, right
after the leader applies the third write or after the first leader is observed, and is back 20 ticks later,
with a disk of 4 unless `disk=` names another; `persist=later` has servers answer before their writes are
synced, as in `java -jar build/chronos.jar power-loss writes persist=later`, and `torn=on` has a crash keep
a drawn prefix of the unsynced writes; the Raft demos and `lab` take `disk=TICKS`, `persist=first|later`,
and `torn=on|off` too, the last two only with a disk; ADR-0038),
`java -jar build/chronos.jar sessions stop` (or `reregister`; registered clients, one cut
off longer than the session timeout, `expiry=T`, 60 by default; the Raft demos take
`expiry=T` too; ADR-0023; `retried=on` retries the clients' registrations and keep-alives
with their numbers, and `maxsessions=N` bounds the open sessions, evicting the least recently
used, ADR-0030; `maxsessions=N` is taken only where clients register: this demo, plans'
cluster lines, and `lab` with clients and `expiry=T`),
`java -jar build/chronos.jar drift lease 100` (or `read-index`, any rate; a reader cut off with a
leader whose clock then runs at that rate per thousand; `lease=B`, the bound, for the Raft demos and
`lab` too, needs `prevote=on` or `leasevote=on`; ADR-0024; `clock=followers` changes every other
server's clock instead, as in `java -jar build/chronos.jar drift lease 4000 clock=followers`, and
`drift=D`, for every demo but `flood` and for `lab`, draws each server's clock rate from 1000 ± D;
ADR-0029),
`java -jar build/chronos.jar ordering` (v0.1 ordering demo), `lab` (window; needs a display),
`script FILE` (replay a lab script), `render FILE PNG`, `axis FILE` (a script's time axis as text) and
`axis-check PLAN [DIR]` (the axis against the view at every tick, and the way back, for plans of lab scripts;
ADR-0037), `record SCRIPT FILE.run` (a script's run as a `chronos-run/1` file with its trace) and
`record PLAN DIR [scenario=NAME] [seed=N]` (each run of a plan with its trace's SHA-256 alone; `trace=full|digest`
chooses the form), `replay FILE.run|DIR` (each run built again from its file's data alone and compared; exit 0, 1 for
a mismatch, 2 for a refused file), `replay-check PLAN [DIR]` (EXP-0043's measures for every run of a plan), and
`lab ... out=FILE` (Save run in the inspector) and `lab FILE.run [out=FILE]` (a run the laboratory wrote, opened at
tick 0 with the rest ahead; ADR-0039), `experiment PLAN` (CSV rows),
`timeline PLAN` (time metrics per run), or `report PLAN DIR` (CSVs with provenance, and
charts; plans with `series` lines also get timeline, timeline-summary, and series tables
and line charts; `cluster` lines run every scenario on other sizes and timings, ADR-0015,
latencies, ADR-0017, snapshot thresholds, ADR-0020, and `bandwidth=B` after the latency
and `chunk=C` after the threshold, with `metrics sizes` for records and catch-up ticks, ADR-0034;
`metrics clients` adds client columns, ADR-0016; `metrics reads` read columns, ADR-0018;
`metrics transfers` transfer columns, ADR-0019; `metrics snapshots` snapshot columns;
`metrics membership` membership-change columns, ADR-0021; `metrics sessions` finish,
reordering, and session columns, and `metrics load` the busiest server, ADR-0022;
`expiry=T` in cluster lines and `metrics expiry` for registrations and expiries, ADR-0023;
`metrics lease` for reads under a lease and fallbacks, ADR-0024; `metrics rounds` for the
probe rounds leaders sent, ADR-0027; `series confirmed` for a
leader that heard from a majority lately, with `unconfirmed_ticks`, ADR-0025; `series committing`
for a leader that committed a client command lately, with `stalled_ticks` and `longest_stall`,
ADR-0031, whose load comes from the `writes-every-*` lab scripts in `docs/06-experiments/data`; `metrics fifo`
for write copies leaders held back, ADR-0028; `drift=D` at the end of every conditions line or none,
a `drift` column, and `metrics clocks` for lease overlaps, clock spread, and the first leader's rank,
ADR-0029; `maxsessions=N` after `expiry=T` in cluster lines and `metrics retention` for copies,
evictions, the peak of open sessions, lost sessions, and retried keep-alives, ADR-0030;
`regions=LETTERS far=TICKS` right after `latency=` in cluster lines, all lines or none, and
`metrics places` for messages between regions and the first leader, ADR-0035; `metrics seen` for
reads below a client's own acknowledged write or below an answer it had heard, and held reads,
ADR-0036; `disk=TICKS [persist=first|later] [torn=on|off]` at the end of every cluster line or none, and
`metrics disk` for syncs, writes lost, votes granted twice, terms led twice, lost commits, and halts,
ADR-0038).
Generated outputs stay in ignored `build/`;
committed datasets live in `docs/06-experiments/data/` and are regenerated at a clean revision.
`tools/LabWalkthrough.java` checks the real window manually (Xvfb in the cloud session).
Record actual command, JDK/OS, result, source revision, and limitations. Report
`not run` or `blocked` honestly. Passing scheduler checks is not Raft correctness or
a benchmark. Finite seeded runs are evidence, not proof. Historical test results do
not validate changed code.

## Maintain the vault with the code

Update status and relevant architecture/OOP notes when behavior changes. Add a
numbered ADR for significant tradeoffs; preserve and link superseded decisions.
Record real experiments under `docs/06-experiments/`, append a dated journal entry,
and refresh handoff/backlog. Use `docs/90-templates/` and relative Markdown links.
Separate accepted design, implemented behavior, planned work, and verified results.

## Git and academic integrity

Inspect user changes first and keep commits focused. Exclude credentials, generated
outputs, local JDKs, IDE caches, and Obsidian workspace/plugin state. Keep GitHub
private. Commit/push only within user/session authorization; never force-push or
publish releases by default. Record AI assistance and explain design tradeoffs so
the student can defend the code. Do not claim student mastery or course approval.
