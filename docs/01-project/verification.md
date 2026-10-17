---
title: "Foundation verification evidence"
type: reference
status: implemented
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# Foundation verification evidence

## Local bootstrap — 2026-10-17

Environment: macOS arm64; Java launcher shims present but no installed JDK reported
by `/usr/libexec/java_home -V`. Gradle was not installed. Git and GitHub CLI were
available and the connected account was `Marioiubas`.

A Temurin 25.0.4.1+1 archive matched vendor SHA-256
`61979887f7506a24a57439ff99adb8b3a7fc89977d9cfe3b8984f58a981b7b9d`.
The initial launcher was terminated with exit 137. Native extraction later reported
`No space left on device`; no usable local Java build/test execution occurred.
A Gradle wrapper-generation attempt exited on the failed Java launcher before
executing the wrapper task. Temporary downloads/toolchains were removed to recover
space. The exact original launcher-termination cause was not established.

The official Gradle 9.1.0 wrapper files were then fetched from the upstream release
revision. Its JAR SHA-256 matched the separately published value:
`76805e32c009c0cf0dd5d206bddc9fb22ea42e84db904b764f3047de095493f3`.
The configured distribution SHA-256 is:
`a17ddd85a26b6a7f5ddb71ff8b05fc5104c0202c6e64782429790c933686c806`.

Local documentation check: `python3 scripts/check-vault.py` passed over 52 Markdown
files and 166 local file links, with required knowledge-note metadata present.
GitHub metadata confirms `Marioiubas/chronos` is private.

## Hosted execution

Pending. The workflow will install Temurin Java 25, run
`./gradlew clean test build --console=plain`, compare repeated `./gradlew --quiet run`
output with the expected trace, and execute `python3 scripts/check-vault.py`.
A committed workflow is not a successful run. Add run URL, revision, exact test
counts, and outcome only after observing completion.

## Limits

No Raft/network/UI/replay code, no benchmark, and no consensus correctness claim.
Native Obsidian UI and Claude Code were not launched. Opus 5.5 availability remains
unverified. [EXP-0001](../06-experiments/EXP-0001-scheduler-determinism.md) tracks
repeatability evidence; [status](status.md) is the current feature summary.
