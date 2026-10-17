---
title: "EXP-0003 — JDK-only foundation verification"
type: experiment
status: verified
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# EXP-0003 — JDK-only foundation verification

## Question and hypothesis

Can Chronos compile, package, run its 13 behavioral cases, check its vault, and
reproduce the expected packaged demo trace using only a full JDK?

## Method and controls

On a clean checkout with JDK 25, run `java tools/Chronos.java verify`. No external
build/test tooling or dependency registry is invoked. Require `--release 25` compilation
with warnings as errors, a standalone JAR, 13 passing registered tests, valid local
Markdown targets and note metadata, and two independent JAR runs matching the
predefined three-event trace. A failed stage/nonzero exit rejects the hypothesis.

The scheduler and original test inputs are unchanged. No RNG, seed, or performance
measurement applies. Build/test utility and explicit assertion/registration code
are the new components under examination.

## Reproducibility and observations

Executed 2026-10-17 (Europe/Athens) in [hosted CI](https://github.com/Marioiubas/chronos/actions/runs/39069034508).
Source revision `a1120e141ab542495a74eff86749610da0dea349`, committed clean checkout.
Environment: Ubuntu 24.04.5 LTS x64, Temurin 25.0.4+1. Command:
`java tools/Chronos.java verify`.

Observed: JDK-only compilation/package succeeded; 13 registered tests passed with
0 failures; the Java vault checker passed 55 Markdown files and 188 local links;
two executions of the standalone JAR matched the predefined expected trace and
each other. The command exited successfully. No external test/build manager or
project scripting runtime was invoked. The project itself requested no dependency
downloads. CI checkout/JDK provisioning is external infrastructure.

No local Java test pass is claimed. The observations support the hypothesis for
this finite foundation run and environment, not arbitrary future changes.

## Limitations

One finite foundation scenario does not prove general correctness, Raft safety,
statistical behavior, persistent replay, or performance. No desktop toolkit is
instantiated. Native Obsidian and Claude Code are not launched by verification.

[Decision](../05-decisions/0005-jdk-only-project.md) ·
[Current status](../01-project/status.md) · [Methodology](methodology.md)
