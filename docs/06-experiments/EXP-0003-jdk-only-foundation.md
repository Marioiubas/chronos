---
title: "EXP-0003 — JDK-only foundation verification"
type: experiment
status: planned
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

Pending hosted execution. Record source revision, JDK vendor/version, runner, command,
run URL, observed test/link counts, and outcome only after the new run completes.
No local Java test pass is claimed.

## Limitations

One finite foundation scenario does not prove general correctness, Raft safety,
statistical behavior, persistent replay, or performance. No desktop toolkit is
instantiated. Native Obsidian and Claude Code are not launched by verification.

[Decision](../05-decisions/0005-jdk-only-project.md) ·
[Current status](../01-project/status.md) · [Methodology](methodology.md)
