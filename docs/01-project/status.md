---
title: "Current implementation and verification status"
type: reference
status: implemented
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Current implementation and verification status

**Current configuration: pure Java, JDK-only v0.1 foundation — audited 2026-10-20;
Java 25 verification of the audited revision is pending.** Application, tests,
build/package utility, and vault checker use only the standard JDK.

| Area | Current implementation | Observed verification |
|---|---|---|
| Application | Java 25 deterministic scheduler; failure freeze now covers any `Throwable` | 15/15 cases passed on a JDK 21 diagnostic build of `5d7a3d2`; Java 25 not run |
| Build/package | Java source-launched JDK compiler/JAR utility (unchanged) | Hosted Java 25 pass at `a1120e1`; local Java 25 run blocked |
| Tests | Explicit Java runner; 15 registered cases (2 added by the audit) | JDK 21 diagnostic: 15 passed, 0 failed; 10/10 injected mutants killed |
| Demo | Packaged headless ordering example (unchanged) | JDK 21 diagnostic JAR matched expected and repeated trace |
| Vault | Java file-link/metadata checker | See [verification](verification.md) for the latest counts |
| GitHub | [Marioiubas/chronos](https://github.com/Marioiubas/chronos) | Private confirmed 2026-10-20; `main` at `256022f`; audit commits local, not pushed |
| Future UI | Swing/AWT plan | No desktop interface implemented |
| Nodes/network/Raft/replay | Future milestones; [v0.2 proposal](v0.2-proposal.md) awaits authorization | Not implemented |

## Audit outcome (2026-10-20)

Every v0.1 acceptance criterion has implementation and test coverage. The audit
fixed one defect and one test gap (see [EXP-0004](../06-experiments/EXP-0004-foundation-audit-mutation-probe.md)):

- An undeclared checked exception from an action propagated without freezing the
  scheduler. `executeNext()` now catches `Throwable`.
- No test detected a drain that runs `maxEvents + 1` events. A finite-queue budget
  test now does.

The required gate, `java tools/Chronos.java verify` on JDK 25, was **blocked** in the
audit environment (JDK 21 only; JDK downloads denied by network policy). The utility
correctly refused with `Chronos requires JDK 25 or newer`. JDK 21 runs are labeled
diagnostics. Hosted CI on JDK 25 runs on the next authorized push.

Earlier hosted evidence remains valid for its own revisions only: JDK-only CI passed
at `a1120e1` ([run 3](https://github.com/Marioiubas/chronos/actions/runs/39069034508))
and at the notes-only `256022f` ([run 4](https://github.com/Marioiubas/chronos/actions/runs/39069166109)).

See [verification](verification.md), [ADR-0005](../05-decisions/0005-jdk-only-project.md),
and the [audit journal](../07-journal/2026-10-20-v0.1-audit.md).
