---
title: "Current implementation and verification status"
type: reference
status: implemented
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# Current implementation and verification status

**Active configuration: pure Java, JDK-only v0.1 foundation.** The previous external
toolchain has been replaced. Its successful CI results remain historical evidence;
the changed build/test utility still requires a new hosted verification run.

| Area | Current state | Evidence |
|---|---|---|
| Application | Standard Java 25 scheduler; behavior preserved | Previous scheduler evidence; recheck with current runner pending |
| Build/package | Java source-launched utility using JDK compiler/JAR APIs | Current execution pending |
| Tests | Same 13 cases, explicit Java runner and checks | Current execution pending |
| Vault checks | Implemented in Java | Current execution pending |
| Private GitHub repo | [Marioiubas/chronos](https://github.com/Marioiubas/chronos) | Previously verified private; update pending push |
| Future UI | Swing/AWT plan only | No desktop interface implemented |
| Nodes/network/Raft/replay | Not implemented | Future milestones |

No local Java test pass is claimed: no usable JDK was installed on the bootstrap
machine. Hosted CI will execute the JDK-only verification. See
[verification](verification.md), [ADR-0005](../05-decisions/0005-jdk-only-project.md),
and [current experiment](../06-experiments/EXP-0003-jdk-only-foundation.md).
