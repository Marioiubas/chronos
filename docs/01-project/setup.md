---
title: "Development environment and commands"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# Development environment and commands

## Required environment

Use a JDK 25 with `JAVA_HOME` pointing at its root (`Contents/Home` on macOS bundles).
The wrapper pins Gradle 9.1.0 with a distribution SHA-256. JUnit is pinned to 5.13.4.
These are reproducible baseline choices; upgrades require an explicit compatibility check.
[Gradle's release notes](https://docs.gradle.org/9.1.0/release-notes.html) confirm Java 25 support.

```sh
java -version
./gradlew --version
./gradlew clean test build
./gradlew --quiet run
python3 scripts/check-vault.py
```

Python 3 is needed only for the documentation-link check. Tests and application use
Java. Reports are generated under `build/reports/tests/test/` and XML under
`build/test-results/test/`; both are ignored by Git. Windows uses `gradlew.bat`.

## Optional project-local JDK

Keep a downloaded JDK under ignored `.tooling/` or another local directory. Obtain
it from the vendor, compare its published SHA-256, and point only the current shell
at it. Do not commit the JDK or machine-specific paths.

```sh
export JAVA_HOME="$PWD/.tooling/jdk/Contents/Home"
export PATH="$JAVA_HOME/bin:$PATH"
./gradlew clean test build
```

The path above is an example: use the actual extracted path. The initial bootstrap attempted a checksum-verified JDK outside the repository,
but local execution failed; see [verification evidence](verification.md).

## Common failures

- “Unable to locate a Java Runtime”: configure JDK 25 before invoking the wrapper.
- Wrong toolchain version: check both `java -version` and `JAVA_HOME`.
- Dependency download failure: inspect the network/registry error; do not report tests
  as executed if Gradle never launched them.
- Failed callbacks: build a fresh scheduler; frozen failure state is intentional.

Open `docs/` directly as the Obsidian vault. Start Claude Code from the repository
root and use the [initialization prompt](../99-claude/initialization-prompt.md).
