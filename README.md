# Chronos

A **pure Java, JDK-only** distributed-systems simulation laboratory for learning
object-oriented design, consensus, and fault tolerance through reproducible experiments.

**Current milestone: v0.1 foundation.** The executable demonstrates a headless
deterministic event scheduler. Virtual nodes, networking, Raft, a Swing/AWT interface,
and persistent replay are future work.

Application code, tests, build/packaging, and the vault checker use only the Java
standard library. No external build system, library, test framework, or scripting
runtime is required. Source and tests target Java 25 without preview features.

## Build, test, and run

Install a full JDK 25 (or newer), make its `java` command available, and run these
commands from the repository root. The same Java commands work on macOS, Linux,
and Windows; only the configured JDK is required.

```sh
java -version
java tools/Chronos.java verify
java -jar build/chronos.jar
```

`verify` compiles the sources with compiler warnings treated as errors, packages a
standalone JAR, runs the dependency-free tests, checks vault links/metadata, and
compares two packaged demo runs against the expected trace. It does not download
anything or contact a dependency registry. Other available tasks:

```sh
java tools/Chronos.java build
java tools/Chronos.java test
java tools/Chronos.java run
java tools/Chronos.java check-docs
java tools/Chronos.java clean
```

The small [Java utility](tools/Chronos.java) uses the JDK compiler and JAR APIs.
The application itself runs normally with `java -jar`. Generated classes, JAR,
successful test report, and demo trace stay under ignored `build/`.

Expected application output (an ordering demo, not a network log):

```text
tick=2 event=earlier
tick=10 event=first-at-ten
tick=10 event=second-at-ten
```

## Evidence envelopes (Rust)

[`rust/`](rust/README.md) checks an evidence bundle Chronos wrote and writes its
IntelligenceOS envelope. It cannot make a bundle yet; see
[ADR-0072](docs/05-decisions/0072-landing-the-work-branch.md).

## Project knowledge

- [Vault home](docs/00-home.md): open `docs/` as an Obsidian vault.
- [Current status](docs/01-project/status.md) and [verification evidence](docs/01-project/verification.md).
- [v0.1 scope](docs/01-project/v0.1-scope.md) and [roadmap](docs/01-project/roadmap.md).
- [CLAUDE.md](CLAUDE.md) and [Claude Code initialization prompt](docs/99-claude/initialization-prompt.md).
- [Setup](docs/01-project/setup.md) and [JDK-only decision](docs/05-decisions/0005-jdk-only-project.md).

## Layout

```text
src/main/java/chronos/     Application, core values, and deterministic scheduler
src/test/java/chronos/     Behavioral tests and a minimal explicit Java test runner
tools/Chronos.java        JDK-only build, test, packaging, and documentation utility
docs/                    Obsidian-compatible Markdown knowledge vault
CLAUDE.md                Claude Code operating instructions
.github/workflows/       Hosted verification with the JDK only
```

The engine stays independent of UI classes and uses logical time. Prefer composition
and small purposeful interfaces. Document design intent, implementation, and observed
results separately. This is educational simulation software. Original material remains
reserved pending an owner-selected license; see [LICENSE](LICENSE).
