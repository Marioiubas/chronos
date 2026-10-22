---
title: "JDK-only environment and commands"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-22
tags: [chronos]
---

# JDK-only environment and commands

## Required environment

Install a full JDK 25 or newer and make its `java` command available. Application
and tests compile with `--release 25` and no preview features. No dependency downloads,
external build system, or scripting runtime is needed after the JDK is installed.

Run from the repository root:

```sh
java -version
java tools/Chronos.java verify
java -jar build/chronos.jar                                   # five-node flood, fixed latency
java -jar build/chronos.jar flood seed=42 jitter=3 loss=150   # seeded jitter and loss (v0.2.1)
java -jar build/chronos.jar raft                              # Raft election, crash, re-election (v0.3)
java -jar build/chronos.jar replicate                         # commands, follower crash and recovery (v0.4)
java -jar build/chronos.jar partition minority-leader         # EXP-0002: 2/3 split, heal (or majority-leader)
java -jar build/chronos.jar partition majority-leader prevote=on  # the same with PreVote (v1.1): no disruptive rejoin
java -jar build/chronos.jar stale-leader checkquorum=on       # a cut-off leader steps down and refuses commands (v1.2)
java -jar build/chronos.jar client exactly-once               # a client retries after the leader crashes; the copy is ignored (v1.5)
java -jar build/chronos.jar stale-read local                  # a reader cut off with the old leader gets a stale value (v1.7; or read-index)
java -jar build/chronos.jar handover transfer                 # the leader hands over before maintenance (v1.8; or crash, lost-target)
java -jar build/chronos.jar catch-up snapshot=8               # a server recovers far behind and installs a snapshot (v1.9; without snapshot=N, entries)
java -jar build/chronos.jar membership add                     # a spare is caught up and added (v1.10; also remove, remove-leader; leasevote=on)
java -jar build/chronos.jar pipeline 4                       # a client with four writes in flight (v1.11; any window of 1 or more)
java -jar build/chronos.jar readers follower                  # three readers at followers, through a read index (v1.11; or read-index)
java -jar build/chronos.jar ordering                          # v0.1 scheduler ordering demo
java -jar build/chronos.jar lab                               # Swing laboratory window (needs a display, v0.5)
java -jar build/chronos.jar lab clients=2 reads=follower window=2   # the window with two clients after the servers (v1.11)
java -jar build/chronos.jar script src/test/fixtures/lab-session.script   # replay a lab script as a trace
java -jar build/chronos.jar render src/test/fixtures/lab-session.script build/lab.png   # picture, no display needed
java -jar build/chronos.jar experiment docs/06-experiments/data/exp-0011.plan          # one CSV row per run (v1.0)
java -jar build/chronos.jar timeline docs/06-experiments/data/exp-0018.plan            # time metrics per run (v1.3)
java -jar build/chronos.jar experiment docs/06-experiments/data/exp-0019.plan          # five clusters, with cluster columns (v1.4)
java -jar build/chronos.jar report docs/06-experiments/data/exp-0011.plan build/report  # runs, summary, charts (v1.0)
```

The `build` task writes the commit (`Chronos-Revision`, read from `.git` files)
and a SHA-256 of `src/main/java` (`Chronos-Source-Digest`) into the JAR
manifest. `report` copies both into the first line of each CSV it writes
([ADR-0011](../05-decisions/0011-experiment-runner.md)). Presentation figures:
[figures](../10-presentation/figures.md).

To check the real window where there is no physical screen (for example in a
cloud container with Xvfb installed):

```sh
xvfb-run -a -s "-screen 0 1440x960x24" java -cp build/classes/main tools/LabWalkthrough.java build/walkthrough
```

## Available tasks

| Command suffix | Behavior |
|---|---|
| `verify` (default) | Clean, compile/package, run tests, check architecture and vault, compare all twenty-seven packaged runs (ten demos, one with PreVote, one with PreVote and CheckQuorum; the smoke experiment's run table and its timeline table; a cluster plan's run table; the `client` demo in three modes; a client plan's run table; a latency plan's run table; the `stale-read` demo in two modes; a reads plan's run table; the `handover` demo's `transfer` and `lost-target` variants; a transfers plan's run table; the `catch-up` demo with and without snapshots; a snapshots plan's run table) with their fixtures twice |
| `build` | Compile main sources and package `build/chronos.jar` |
| `test` | Compile main/tests and run the explicit Java test suites |
| `run` | Build and run the default (flood) demo |
| `check-architecture` | Forbid nondeterministic APIs and upward imports in deterministic packages; separate rules for the AWT packages `ui` and `chart` |
| `check-docs` | Validate local Markdown file targets and required note metadata |
| `clean` | Remove generated `build/` only |

For example: `java tools/Chronos.java test`. The same command syntax works on
macOS, Linux, and Windows. The utility uses the current JDK's compiler and launches
child Java processes from that same installation. It never calls another language.

The successful test report is `build/test-results.txt`. Full verification also
writes `build/demo-trace.txt`, `build/seeded-trace.txt`, `build/raft-trace.txt`, and `build/ordering-trace.txt`, even when they differ
from the fixtures in `src/test/fixtures/`, so a mismatch can be inspected. Failed
test output appears in the terminal/CI log.
Classes and packaged JAR stay under `build/`, which is ignored by Git.

## Troubleshooting

- Missing runtime: install/configure a full JDK and check `java -version`.
- JDK older than 25: the utility exits with `Chronos requires JDK 25 or newer`.
  Install JDK 25; do not lower the guard in the project. A lowered scratch copy is
  only a diagnostic (see [verification](verification.md), 2026-10-20).
- A JRE without the compiler: use a full JDK; the utility requires `javac` via its API.
- Wrong directory: run from the root containing `src/`, `tools/`, and `CLAUDE.md`.
- Failed compilation/tests/docs: the utility exits nonzero; do not call later checks
  passed if an earlier prerequisite failed.
- Failed simulation callback: create a fresh scheduler; failure freeze is intentional.

The original bootstrap machine had no installed JDK and its temporary setup failed.
See [verification](verification.md) for historical details and current hosted evidence.
Open `docs/` as an Obsidian vault and start Claude Code at the repository root with
its [initialization prompt](../99-claude/initialization-prompt.md).
