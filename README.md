# Chronos

A Java distributed-systems simulation laboratory for learning object-oriented design,
consensus, and fault tolerance through reproducible experiments.

**Current milestone: v0.1 foundation.** The executable currently demonstrates only a
headless deterministic event scheduler. Virtual nodes, networking, Raft, JavaFX,
persistent replay, and time travel are future milestones.

## Start here

- [Vault home](docs/00-home.md): the Obsidian-compatible knowledge base.
- [Current status](docs/01-project/status.md): implementation and verification evidence.
- [v0.1 scope](docs/01-project/v0.1-scope.md) and [roadmap](docs/01-project/roadmap.md).
- [CLAUDE.md](CLAUDE.md): instructions automatically available to Claude Code.
- [Claude Code initialization prompt](docs/99-claude/initialization-prompt.md).

## Build and run

Install a JDK 25 and set `JAVA_HOME` to its installation directory. Gradle is supplied
by the checked-in wrapper; a system Gradle installation is unnecessary. The first
wrapper/build invocation downloads the pinned distribution and test dependencies.

```sh
java -version
./gradlew --version
./gradlew clean test build
./gradlew --quiet run
python3 scripts/check-vault.py
```

Windows: use `gradlew.bat` in place of `./gradlew`. Compilation targets Java 25 without
preview features. Gradle 9.1.0 and JUnit 5.13.4 are intentionally pinned baseline
versions, not a claim to be the newest releases.

Expected application output (an ordering demo, not a network log):

```text
tick=2 event=earlier
tick=10 event=first-at-ten
tick=10 event=second-at-ten
```

See [setup](docs/01-project/setup.md) for a project-local JDK option and troubleshooting.

## Repository layout

```text
CLAUDE.md                       Claude Code operating instructions
build.gradle.kts                Java 25, application, JUnit 5
src/main/java/chronos/
  app/                          Headless composition root
  core/                         Immutable time and clock contract
  simulation/                   Deterministic scheduler and action contract
  network/                      Planned package boundary only
  consensus/                    Planned package boundary only
  visualization/                Planned package boundary only
src/test/java/chronos/           Scheduler and time contract tests
docs/                           Open this directory as an Obsidian vault
scripts/check-vault.py           Local Markdown-link check
.github/workflows/ci.yml         Foundation checks
```

## Working principles

Keep the engine independent of JavaFX, use logical time, and build Raft in separately
tested stages. Prefer composition and small purposeful interfaces. Documentation must
distinguish design intent, implemented behavior, and observed results.

This is educational simulation software, not a production consensus library.
Original project material is reserved pending an owner-selected license; see [LICENSE](LICENSE).
