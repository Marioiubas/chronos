---
title: "ADR-0005 — Pure Java and the JDK standard library"
type: adr
status: accepted
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# ADR-0005 — Pure Java and the JDK standard library

## Context and supersession

The user requested “make it pure java.” This supersedes the external build/testing
selection and future UI toolkit in [ADR-0002](0002-java-gradle-headless.md).
The scheduler behavior and v0.1 scope remain unchanged.

## Decision

Keep Java 25 as the application target. Require a full JDK 25 or newer. Use no
third-party libraries for application, tests, build/package tooling, or vault checks.
A source-launched `tools/Chronos.java` invokes the standard JDK compiler/JAR APIs,
runs explicit Java behavioral test suites, checks Markdown links, and verifies the
packaged demo twice. Failed commands/tests return a nonzero process exit.

Retain the same 13 original behavioral cases. Small explicit checks are always active
and need no JVM assertion flag. Test cases are registered by method reference; no
annotations, reflection-based framework, package downloads, or special launcher.
Future visualization uses JDK Swing/AWT; no UI is implemented in this milestone.

## Alternatives and consequences

An external build/test framework would be conventional but adds non-JDK requirements.
Shell-only scripts would be short but introduce platform differences and another
runtime. The small Java utility keeps one command portable while remaining ordinary
Java source. It is project tooling, separate from the simulation engine.

The project now maintains its own small test registration/check helper rather than
relying on a framework. Future tests must be registered explicitly. Compiler warnings
are errors; generated classes/JAR/reports stay in ignored `build/`. The utility handles
current Java sources only; add resource packaging deliberately if a later UI needs it.
Swing updates will run on its event-dispatch thread while simulation state remains
separate; UI timing must never decide simulated event ordering.

## Validation

Run `java tools/Chronos.java verify` with the JDK only. Require compilation/package,
all behavioral cases, metadata/links, and expected/repeated packaged output to pass.
Record observed results in [EXP-0003](../06-experiments/EXP-0003-jdk-only-foundation.md)
and [verification](../01-project/verification.md); old green CI is not sufficient.
