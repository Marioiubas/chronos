# Chronos

A **pure Java, JDK-only** distributed-systems simulation laboratory for learning
object-oriented design, consensus, and fault tolerance through reproducible experiments.

**Current state: v0.3 Raft elections complete.** Five virtual nodes exchange
immutable messages over a fixed topology inside one deterministic event scheduler.
Per-link latency is fixed, or varied with seeded jitter and loss (SplitMix64 keyed
streams). On top of that, five Raft nodes elect a leader with randomized timeouts,
keep it with heartbeats, and elect a new one after a scheduled crash. An invariant
monitor checks every run. The same seed always prints the same trace. Log
replication, recovery, partitions, a Swing/AWT interface, and persistent replay are
future work.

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
java -jar build/chronos.jar ordering
```

`verify`:
- compiles the sources with compiler warnings treated as errors;
- packages a standalone JAR and runs the dependency-free tests;
- checks architecture rules and vault links/metadata;
- runs both demos twice and compares them with committed fixtures.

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
# chronos-trace/3 scenario=flood-once nodes=5 links=12 rng=splitmix64 seed=0 jitter=0 loss=0
t=0 SENT #1 n1->n2 Rumor[text=hello, hops=1]
t=0 SENT #2 n1->n3 Rumor[text=hello, hops=1]
t=1 DELIVERED #1 n1->n2 Rumor[text=hello, hops=1]
...
t=7 DELIVERED #5 n3->n1 Rumor[text=hello, hops=3]
# idle t=7 events=13 sent=8 delivered=8 dropped=0 timers=0 notes=0 crashes=0 draws=0
```

With `seed=42 jitter=3 loss=150`, two forwarded copies are lost and the rumor never
reaches n4 or n5 ([fixture](src/test/fixtures/flood-seeded.trace)).

`java -jar build/chronos.jar raft` elects a leader among five Raft nodes, crashes it
at t=80, and re-elects ([fixture](src/test/fixtures/raft.trace), 335 lines):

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

`java -jar build/chronos.jar ordering` prints the v0.1 scheduler ordering demo:

```text
tick=2 event=earlier
tick=10 event=first-at-ten
tick=10 event=second-at-ten
```

## Project knowledge

- [Vault home](docs/00-home.md): open `docs/` as an Obsidian vault.
- [Current status](docs/01-project/status.md) and [verification evidence](docs/01-project/verification.md).
- [v0.2 scope](docs/01-project/v0.2-proposal.md), [ADR-0006](docs/05-decisions/0006-virtual-network-model.md), and [roadmap](docs/01-project/roadmap.md).
- [CLAUDE.md](CLAUDE.md) and [Claude Code initialization prompt](docs/99-claude/initialization-prompt.md).
- [Setup](docs/01-project/setup.md) and [JDK-only decision](docs/05-decisions/0005-jdk-only-project.md).

## Layout

```text
src/main/java/chronos/     core values, scheduler, virtual network, application demos
src/test/java/chronos/     Behavioral tests and a minimal explicit Java test runner
src/test/fixtures/         Expected demo traces compared by verify
tools/Chronos.java         JDK-only build, test, packaging, architecture, and docs utility
docs/                      Obsidian-compatible Markdown knowledge vault
CLAUDE.md                  Claude Code operating instructions
.github/workflows/         Hosted verification with the JDK only
```

The engine stays independent of UI classes and uses logical time. Prefer composition
and small purposeful interfaces. Document design intent, implementation, and observed
results separately. This is educational simulation software. Original material remains
reserved pending an owner-selected license; see [LICENSE](LICENSE).
