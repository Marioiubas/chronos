---
title: "Current implementation and verification status"
type: reference
status: verified
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Current implementation and verification status

**Current configuration: pure Java, JDK-only v0.1 foundation — audited and verified
on Java 25 at `6c17477` (2026-10-20).** Application, tests, build/package utility,
and vault checker use only the standard JDK. v0.1 is complete; v0.2 is not authorized.

| Area | Current implementation | Observed verification |
|---|---|---|
| Application | Java 25 deterministic scheduler; failure freeze covers any `Throwable` | Temurin 25.0.4.1+1: `verify` passed at `6c17477` |
| Build/package | Java source-launched JDK compiler/JAR utility (unchanged) | `--release 25`, warnings as errors, standalone JAR: passed |
| Tests | Explicit Java runner; 15 registered cases (2 added by the audit) | 15 passed, 0 failed; 10/10 injected mutants killed on Java 25 |
| Demo | Packaged headless ordering example (unchanged) | Two JAR runs matched expected trace; `java -jar` exit 0 |
| Vault | Java file-link/metadata checker | 58 Markdown files; 227 links at `6c17477`, 233 after the Java 25 record; metadata present |
| GitHub | [Marioiubas/chronos](https://github.com/Marioiubas/chronos) | Private; audit branch `claude/blissful-gates-63nq3i` pushed at `6c17477`; `main` at `256022f` |
| Hosted CI | Foundation CI (Temurin 25) on push | Run 5 at `6c17477` **did not start**: account Actions spending limit/payment block |
| Future UI | Swing/AWT plan | No desktop interface implemented |
| Nodes/network/Raft/replay | Future milestones; [v0.2 proposal](v0.2-proposal.md) awaits authorization | Not implemented |

## Audit outcome (2026-10-20)

Every v0.1 acceptance criterion now has implementation, test coverage, and a Java 25
pass. The audit fixed one defect and one test gap (see
[EXP-0004](../06-experiments/EXP-0004-foundation-audit-mutation-probe.md)):

- An undeclared checked exception from an action propagated without freezing the
  scheduler. `executeNext()` now catches `Throwable`.
- No test detected a drain that runs `maxEvents + 1` events. A finite-queue budget
  test now does.

The Java 25 gate was first **blocked**: only JDK 21 was present and JDK downloads
were denied. After the user widened the session's network access, Temurin
25.0.4.1+1 was downloaded with its vendor checksum verified. The unmodified
`java tools/Chronos.java verify` and `java -jar build/chronos.jar` then passed in that
cloud session. This is a local run, not hosted CI. Details: [verification](verification.md).

Earlier hosted evidence remains valid for its own revisions only: JDK-only CI passed
at `a1120e1` ([run 3](https://github.com/Marioiubas/chronos/actions/runs/39069034508))
and at the notes-only `256022f` ([run 4](https://github.com/Marioiubas/chronos/actions/runs/39069166109)).

See [verification](verification.md), [ADR-0005](../05-decisions/0005-jdk-only-project.md),
and the [audit journal](../07-journal/2026-10-20-v0.1-audit.md).
