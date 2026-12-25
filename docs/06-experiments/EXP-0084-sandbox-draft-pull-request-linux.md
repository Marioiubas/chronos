---
title: "EXP-0084 — Is Sandbox's draft pull request 27 good on Linux? (ADR-0070)"
type: experiment
status: verified
created: 2026-12-25
updated: 2026-12-25
tags: [chronos]
---

# EXP-0084 — Is Sandbox's draft pull request 27 good on Linux? (ADR-0070)

**The repairs are public** since 2026-12-25, as the draft [Sandbox pull request 27](https://github.com/Marioiubas/sandbox/pull/27). The owner decided that.
**It was merged on 2026-12-25 at 17:40 UTC** from the owner's GitHub account, with a third commit, `a207ee2` (see below). The Linux tests of that commit came after the merge.

## Question

Two small commits follow the fourth repair ([EXP-0083](EXP-0083-sandbox-fourth-repair-linux.md)). The first makes the corrections of the [fifth request](sandbox-authority-fifth-request.md). The second repairs what
Sandbox's own CI found on its gVisor prototype. Do the corrections do what they should on Linux? Does anything that worked fail now?

**Answer:** the corrections hold, and nothing the author tried got worse. The [AI review](ai-review-sandbox-draft-pull-request.md) found one case that `brokerd.pid` still misses, and small things.

## Kinds of result

Implementation tests: Sandbox's own suite and CI, and trials by hand on the real programs. Nothing here is a simulated result, campaign evidence or an observation of production.

## Versions

| Item | Value |
|---|---|
| First commit | `4e92980ba109db5b35a7fd63b1762095121967cb`, on `f70807d` |
| Second commit, head of the pull request | `6ef747d957cc8197982ce3475f91b07022cad9fb`. It changes the gVisor prototype, one test and that test's server, not the normal programs |
| Base | `main` at `bcc877a` |
| Where from | Fetched from GitHub, read only. `f70807d` there has the tree that EXP-0083 tested, `6eef7c81` |
| Machine | Linux x86_64 container, kernel 6.18.44, 4 cores, run as root, bubblewrap, no KVM; debug builds |

## Sandbox's own checks, run here

| Check | `4e92980` | `6ef747d` |
|---|---|---|
| The whole suite, in two halves at once | 764 passed, **1 failed**, 4 ignored | 764 passed, **1 failed**, 4 ignored |
| The one again, not as root (`i1_the_daemon_is_not_dumpable`) | passes | passes, 3 of 3 |
| clippy for all targets with `-D warnings`, fmt | clean | clean |
| clippy and library tests of `launcher` with the gVisor feature | not run | clean; 69 passed, 1 ignored |

**Not run here:** a real gVisor guest, KVM, cvc5, real cgroup controllers, macOS.

## The corrections

| | Tried | Result |
|---|---|---|
| `brokerd.pid` | A frozen child of the broker, SIGTERM (special build, as in EXP-0083) | The file stays, and so does the daemon; the next daemon is refused after 15 s. On `f70807d` the file went after 10.0 s |
| The same | Another process of the attempt is stuck | File and daemon both gone after 6.5 s, as before |
| The same, repeated after the review | A frozen process of an **MCP server** | **The file goes after 0.02 s and the daemon stays** (P1 of the review) |
| Test for T17 | With the stub of `66b7442`, so with the real `splice` fault | **Fails after 90 s with "no end within 90 s".** Before, it hung. Its author could not try this on a Mac |
| The same | With the repaired stub | 6 of 6 passed, about 1 s each |
| Test for T16 | On the source of `66b7442` | Fails with `TimedOut`, 3 of 3 |
| The same | Three at once beside 4 and beside 12 busy loops on 4 cores | 6 of 6 passed, in 27 to 34 s. On `f70807d` 3 of 3 failed beside 12 |
| gVisor probe, new test | With the old probe | Fails, 20 of 20 |
| The same | With the new probe | 30 of 30 passed |

## The faults again, on the real programs

T1 to T5, T7 to T10 and T13 to T17 were tried again, on `4e92980`. All end as in EXP-0083. T16: 0 of 30 `timed_out`. T17: 20 of 20 answers. T13: six cases, each over within 0.3 s, and the next attempt succeeded. T14: the
stranger lived in 8 of 8. T15: 19.9 s. T6, T11, T12 and T18 were not repeated by hand. The suite covers them, and their code did not change.

## Sandbox's CI

- **On `4e92980`:** the tests passed on Ubuntu 22.04 and 24.04 and on macOS 15 and 26, and so did the Firecracker job on KVM. **`tiers`, the gVisor job, failed** in two tests.
- **On `6ef747d`:** all jobs passed, `tiers` and the fuzzing job too. `real-mcp` and `real-github` were skipped, as on the commit before.

## The last commit, `a207ee2`, and the merge

It answers the [sixth request](sandbox-authority-sixth-request.md): the file `brokerd.pid` is removed last, after the daemon's threads are gone. `main` is at `4ede5de73e5de67222cb72b639e5b8c7723c0d80`, and its git tree is that of
`a207ee2cf61b8c0b9ea26bae5ffe2a44acbeaad4`, `342f5e5c`. All CI jobs passed on that commit before the merge; `real-mcp` and `real-github` were skipped.

| Check on Linux | Result |
|---|---|
| The whole suite, in two halves at once | 765 passed, **1 failed**, 4 ignored |
| The one again, not as root | passes, 3 of 3. One try before failed because the author had given it the shared `/tmp` as home |
| clippy, also with the gVisor feature, fmt | clean |
| A frozen process of an MCP server, SIGTERM (special build) | The file and the daemon both stay for the 32 s watched; the next daemon is refused after 15.1 s; when the process goes, both are gone. On `6ef747d` the file went after 0.02 s |
| The same, ended with `broker daemon stop` | the same |
| A frozen process of the agent | the same |
| While an MCP server's program is hashed, which Sandbox had not tried | The file and the daemon both stay for the 20 s watched. On `6ef747d` the file went after 0.06 s |
| An ordinary stop | both gone after 0.06 s |
| The new tests, `m17_ending` | 3 of 3 rounds pass, and 2 of 2 beside 12 busy loops on 4 cores |
| The same with the removal of `6ef747d` put back | the one for an MCP server fails, as it should |

The [AI review of this commit](ai-review-sandbox-last-commit.md) came after the merge: good with corrections. It found that a session given up after 10 s never gets its end row in the audit log. That is older than this pull request.

## Limits

One machine and one kernel. The special build changes how the broker finds cgroups. A frozen process stands in for one that cannot die.
