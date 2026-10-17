---
title: "Current session handoff"
type: reference
status: implemented
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# Current session handoff

## Current task and constraint

The user requested **pure Java**. Application, tests, build/package utility, and
vault checker now use the JDK only. The scheduler's public behavior and all 13
original behavioral cases are preserved. The future UI plan uses Swing/AWT from
the JDK; there is still no desktop interface, network, Raft, or replay implementation.

Read [status](../01-project/status.md), [ADR-0005](../05-decisions/0005-jdk-only-project.md),
and the [engine contract](../02-architecture/deterministic-engine.md) before changing code.
The older build ADR is superseded. Historical green CI does not validate this changed
configuration; current JDK-only execution is pending in the new experiment record.

## Build and verify

```sh
java tools/Chronos.java verify
java -jar build/chronos.jar
```

Use a full JDK 25 or newer from the repository root. No external dependency manager,
library, test framework, or scripting runtime is needed. Inspect generated outputs
under ignored `build/`. Refer to [setup](../01-project/setup.md) for individual tasks.

Repository: [Marioiubas/chronos](https://github.com/Marioiubas/chronos), private,
default branch `main`. Preserve visibility and user changes. The bootstrap machine
had no installed JDK; prior temporary downloads were removed after setup failures.
Use hosted verification rather than pretending local Java ran successfully.

Use the [Claude initialization prompt](initialization-prompt.md) to audit v0.1,
maintain the vault, and stop before implementing v0.2. Opus 5.5 availability has not
been verified and Claude Code has not been launched. Course policy, student
understanding, and an original-code license remain open owner/course matters.
