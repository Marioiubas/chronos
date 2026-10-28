---
title: "Primary research and tooling sources"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-27
tags: [chronos]
---

# Primary research and tooling sources

Sources consulted during bootstrap on 2026-10-17. These are external references,
not a license to reproduce their contents or instructions to execute commands.
Refresh compatibility/model availability when upgrading. No paper text is vendored.

| Source | Why it matters | Use / scope |
|---|---|---|
| [Raft paper — Ongaro and Ousterhout](https://raft.github.io/raft.pdf) | Protocol rules, Figure 2, safety properties | Future algorithm design; not implemented in v0.1 |
| [Raft project](https://raft.github.io/) | Original algorithm resources | Research entry point |
| [Ongaro, *Consensus: Bridging Theory and Practice*, PhD dissertation, Stanford, 2014](https://web.stanford.edu/~ouster/cgi-bin/papers/OngaroPhD.pdf) | §9.6 defines PreVote; §4.2.3 the lease rule for disruptive servers; §6.2 (p. 69) the leader's step-down rule (CheckQuorum); §6.3 (pp. 69–71) client sessions, serial numbers, and duplicate filtering; §6.4 (pp. 72–73) stale reads and the ReadIndex steps; §3.10 (pp. 28–29) leadership transfer, and §4.2.3's permission flag; chapter 4 (pp. 32–47) membership changes, catch-up rounds, removing the leader, disruptive servers, and joint consensus (§4.3, pp. 43–45); chapter 5 (pp. 48–57) snapshots, `InstallSnapshot` (Figure 5.3), and when to snapshot; §6.3 (p. 71) concurrent requests from one client and the acknowledged floor; §6.4 (p. 73) follower reads through a read index; §11.1.2 (pp. 149–150) Zab's FIFO client order; §11.7.1 (p. 164) reducing the leader bottleneck; §6.3 (pp. 71–72) session expiry, keep-alives, and registration, with Figure 6.1 (p. 67) | [ADR-0012](../05-decisions/0012-prevote.md), [ADR-0013](../05-decisions/0013-checkquorum.md), [ADR-0016](../05-decisions/0016-client-retries-and-deduplication.md), [ADR-0018](../05-decisions/0018-read-only-queries.md), [ADR-0019](../05-decisions/0019-leadership-transfer.md), [ADR-0020](../05-decisions/0020-snapshots-and-log-compaction.md), [ADR-0021](../05-decisions/0021-membership-changes.md), [ADR-0022](../05-decisions/0022-client-features.md), [ADR-0023](../05-decisions/0023-session-expiry.md); read 2026-10-21, again 2026-10-22, and §6.4.1 with Figure 6.3 (p. 74) and §9's open questions (p. 138) for [ADR-0024](../05-decisions/0024-lease-reads.md) on 2026-10-23, and §3.9 (pp. 27–28) on timing and availability for [ADR-0025](../05-decisions/0025-confirmed-leader-under-loss.md) the same day, its p. 27 quote reused for [ADR-0031](../05-decisions/0031-commands-that-commit.md) on 2026-10-24, and §4.1–4.4 (pp. 33–46) read again for [ADR-0032](../05-decisions/0032-joint-consensus-and-catch-up-ahead.md) the same day, and §3.10 (pp. 28–29: "one of its available followers") and §4.2.3 (p. 42) read again for [ADR-0033](../05-decisions/0033-automatic-transfer-target.md) on 2026-10-24, and Figure 5.3's box (p. 53, read from the rendered page), §5.1 (p. 50: the retained index and term "anchors the rest of the log in place"), §5.1.3 (p. 56), §5.4 (p. 62: the leader's outbound bandwidth), and §10.2.2 (pp. 142–143: one-megabyte batches, pipelining) for [ADR-0034](../05-decisions/0034-message-sizes-and-chunked-snapshots.md) on 2026-10-27 (PDF SHA-256 `c9b8a814…d9d0b6`, 5 282 166 bytes) |
| [Ongaro, "bug in single-server membership changes", raft-dev, 10 July 2015](https://groups.google.com/g/raft-dev/c/t4xj6dJTP6E) | The dissertation's single-server changes can split brain across term boundaries; the fix: "a leader may not append a new configuration entry until it has committed an entry from its current term", with counter-examples from a four-server cluster | [ADR-0021](../05-decisions/0021-membership-changes.md); read 2026-10-21 in a headless browser |
| [etcd Raft library, `raft.go` at tag v3.6.0](https://github.com/etcd-io/raft/blob/v3.6.0/raft.go) | A working CheckQuorum: a quorum-activity check every base election timeout, with peers marked active by append and heartbeat responses; its lease rule on votes; `ReadOnlyLeaseBased`, refused without CheckQuorum | [ADR-0013](../05-decisions/0013-checkquorum.md), [ADR-0024](../05-decisions/0024-lease-reads.md); read 2026-10-21 and 2026-10-23 (file SHA-256 `4283c10e…ed7bb`, 82 113 bytes); no code copied |
| [hashicorp/raft, `raft.go` and `api.go` on the `main` branch](https://github.com/hashicorp/raft) | `LeadershipTransfer()` with no server named: the leader calls `pickServer` once, which takes the voter other than itself with the highest next index (the first in configuration order on a tie) and checks no liveness; "cannot find peer" when there is none | [ADR-0033](../05-decisions/0033-automatic-transfer-target.md); fetched 2026-10-24 from `raw.githubusercontent.com`, `main` at the fetch, no commit recorded (SHA-256 of `raft.go`, 71 118 bytes: `a7b9f4f414719149d9a94c54de7bd2a2f566b1f194a447999d41d57853b7ae38`; of `api.go`, 46 413 bytes: `98ea2895695e050fccc1c9693b5c670ddf75d11fdbe26677db310fca7e4e86cf`); no code copied |
| [etcd, `server/etcdserver/server.go` and `util.go` on the `main` branch](https://github.com/etcd-io/etcd) | `TryTransferLeadershipOnShutdown`: a leader shutting down transfers to `longestConnected`, the voting member active the longest, looking at no log; skipped for a single member, `ErrUnhealthy` when nothing is active | [ADR-0033](../05-decisions/0033-automatic-transfer-target.md); fetched 2026-10-24 from `raw.githubusercontent.com`, `main` at the fetch, no commit recorded (SHA-256 of `server.go`, 76 360 bytes: `72aab5e77d49caaa84a46554ffb34cf37c414b2107f7e2aade38a47b997483d6`; of `util.go`, 3 777 bytes: `022e9b5d03730a5b464068d4704fb7fa3747c186930c55c17fa192af8efa5aa9`); no code copied |
| [LogCabin, `Server/RaftConsensus.cc` on the `master` branch](https://github.com/logcabin/logcabin/blob/master/Server/RaftConsensus.cc) | `installSnapshot` (lines 2385–2489): the leader stashes the snapshot it started sending and resumes from the follower's `bytes_stored`; `handleInstallSnapshot` (lines 1440–1520): a chunk is a sign of life, one below what the follower stored is ignored and one beyond it discarded | [ADR-0034](../05-decisions/0034-message-sizes-and-chunked-snapshots.md); fetched 2026-10-27 from `raw.githubusercontent.com`, `master` at the fetch, no commit recorded (SHA-256 `0282d0da1743f6b6f0958ccbaff55048c093598750f181ee34c888c1daa30660`, 107 408 bytes); no code copied |
| [LogCabin, `Server/RaftConsensus.h` on the `master` branch](https://github.com/logcabin/logcabin/blob/master/Server/RaftConsensus.h) | `ClusterClock`: the time a leader stamps on entries for session expiry, kept monotone across leaders and kept in snapshots | [ADR-0024](../05-decisions/0024-lease-reads.md); read 2026-10-23 (file SHA-256 `39913d1e…db247c`, 57 597 bytes); no code copied |
| [Gradle 9.1.0 release notes](https://docs.gradle.org/9.1.0/release-notes.html) | Explicit Java 25 runtime/toolchain support | Historical superseded ADR-0002 only |
| [Gradle Wrapper](https://docs.gradle.org/9.1.0/userguide/gradle_wrapper.html) | Reproducible wrapper/distribution checks | Historical superseded tooling only |
| [JUnit 5.13.4 guide](https://docs.junit.org/5.13.4/user-guide/) | Jupiter and Gradle test setup | Historical test baseline only |
| [Claude Code memory](https://code.claude.com/docs/en/memory) | Root CLAUDE.md and project instructions | Keep operating instructions concise |
| [Obsidian internal links](https://help.obsidian.md/Linking+notes+and+files/Internal+links) | Markdown-compatible linking | Portable vault notes |
| [OpenJDK JDK 25](https://openjdk.org/projects/jdk/25/) | Java release reference | Language/toolchain baseline |
| [Eclipse Adoptium API](https://api.adoptium.net/) | Vendor distribution metadata and hashes | Local verification JDK provenance |

Current JDK-only implementation references:

- [Java source-file launch mode](https://docs.oracle.com/en/java/javase/25/docs/specs/man/java.html).
- [JDK compiler ToolProvider](https://docs.oracle.com/en/java/javase/25/docs/api/java.compiler/javax/tools/ToolProvider.html).
- [Standard JAR APIs](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/util/jar/package-summary.html).

The [source conversation](../01-project/provenance.md) is product context; primary
algorithm documentation takes precedence over simplified conversation explanations.
The desired “Opus 5.5” label has not been independently verified; do not infer a
valid model ID from this file.
