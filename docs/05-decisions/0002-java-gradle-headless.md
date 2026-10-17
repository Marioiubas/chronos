---
title: "ADR-0002 — Java 25 and a headless Gradle foundation"
type: adr
status: superseded
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# ADR-0002 — Java 25 and a headless Gradle foundation

**Superseded by [ADR-0005](0005-jdk-only-project.md)** after the user requested
a pure Java project. This record preserves the original choice; its tooling and
UI selection are no longer current instructions.

## Context

The source specification prefers modern Java, Gradle Kotlin DSL, JUnit 5, and an
eventual JavaFX interface. A clean engine must run without a graphical toolkit.

## Decision

Use Java 25 without preview features, Gradle Wrapper 9.1.0 with distribution checksum,
and JUnit 5.13.4 through the BOM. Use one Gradle project with package boundaries,
standard Java application/test source sets, compiler warnings as errors, and no
production dependencies. Defer JavaFX and a multi-module split.

## Alternatives

Java 21 is a possible course-compatibility fallback, but is not silently substituted.
Maven is viable but differs from the requested Gradle direction. Multiple modules
could enforce dependencies but add little value for five foundation types.

## Consequences

A JDK 25 is required and must be made available locally and in CI. Baselines are pinned
for reproducibility, not claimed as newest. Dependency or JDK upgrades require
re-running foundation checks and updating setup notes. Course toolchain approval
remains unresolved. No Gradle toolchain auto-download plugin is added.

## Validation

[Gradle 9.1 release notes](https://docs.gradle.org/9.1.0/release-notes.html) explicitly
support Java 25. Run the wrapper on a verified JDK and record [results](../01-project/verification.md).
See [setup](../01-project/setup.md).
