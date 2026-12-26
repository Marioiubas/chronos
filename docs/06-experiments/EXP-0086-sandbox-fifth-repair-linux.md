---
title: "EXP-0086 — Does Sandbox's repair of T19 to T21 hold on Linux? (ADR-0070)"
type: experiment
status: verified
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# EXP-0086 — Does Sandbox's repair of T19 to T21 hold on Linux? (ADR-0070)

**Public since 2026-12-26**, as the draft [Sandbox pull request 33](https://github.com/Marioiubas/sandbox/pull/33), by the owner's decision. Its last commit is tested [below](#the-published-commit).

## Question

Sandbox's session repaired T19 to T21 ([EXP-0085](EXP-0085-sandbox-merged-model.md)) and the small points of the [eighth request](sandbox-authority-eighth-request.md) in a local commit, `e0d1d84`. Does the repair hold on
Linux, did it break anything, and is it fit to publish?

**Answer: it holds, and nothing that was tried got worse. It is fit to publish once it is merged with today's `main` and three notes are corrected.** A trial merge passes the same checks. The
[AI review](ai-review-sandbox-fifth-repair.md) found nothing that blocks it. Whether it is published is the owner's decision.

## Kinds of result

Implementation tests: Sandbox's own suite, and trials by hand on the real programs. Nothing here is a simulated result, campaign evidence or an observation of production.

## Versions

| Item | Value |
|---|---|
| Before | `00c5bc8`, public, part of Sandbox's phase 20. It contains `4ede5de` |
| After | `e0d1d84614072eb1178015dc833e9992b3f40537`, tree `e58138139bb47c1841f66fcbf7a16916bcf17132`, seven commits on `00c5bc8`, 35 files |
| Trial merge | `e0d1d84` with the public `main` at `5db559eb12311719549003375cce41b7ac8369bf`, tree `453bd70c`. **Local, never committed or pushed** |
| Where from | A git bundle read from the owner's Mac; checksum, commit and tree compared |
| Machine | Linux x86_64 container, kernel 6.18.44, 4 cores, run as root, bubblewrap, no KVM; debug builds |

## Sandbox's own checks, run here

| Check | `e0d1d84` | Trial merge |
|---|---|---|
| The whole suite, in two halves at once | 835 passed, **1 failed**, 4 ignored | 853 passed, **1 failed**, 4 ignored |
| The one again, not as root (`i1_the_daemon_is_not_dumpable`) | passes | not repeated |
| clippy for all targets with `-D warnings`, also `launcher` with the gVisor feature; fmt | clean | clean |
| `brokerd`'s 206 library tests, four times beside clippy and the next line | 4 of 4 pass | not repeated |
| `m17_ending` and `m17_over`, twice | 2 of 2 pass | not repeated |

The first run of the trial merge failed in 67 tests. **That was the author's mistake:** the copy was under `/tmp`, which the sandbox hides from what it runs. In another folder it passes.

## The faults on the real programs

Delays were placed by a tool, as before. One run each unless it says otherwise; the reviewer repeated them with scripts of their own. Output: [trials](data/sandbox-trials-2026-12-26/trials.txt).

| | `00c5bc8` | `e0d1d84` | Trial merge |
|---|---|---|---|
| **T19**, log locked for 7 s | The refused attempt's server worked until 17.98 s after the answer | It never started | It never started |
| **T20**, state file slow by 4 s: the agent and its server after the row | 3.97 s and 3.99 s | 0.20 s and 0.21 s | 0.14 s and 0.17 s |
| **T20**, revocation of 2 s, file slow by 6 s, attempt 3.5 s after the row | stopped as revoked | succeeds | succeeds |
| **T20** for a delegated capability, file slow by 5 s (first time on the real program) | 4.95 s | 0.18 s | 0.22 s |
| **T21**, launching thread held for 6 s | exit 1, and `approval.granted` on record | exit 1, no such row, still pending | the same |

| Also tried | `00c5bc8` | `e0d1d84` |
|---|---|---|
| A second revocation while the first one's file is slow | its row waits 5.0 s, its agent goes on for 5.0 s more | row at once, agent ends after 0.20 s |
| A revocation while a fence's file is slow by 5 s | its agent ends 10.1 s after the fence was asked for | after 0.78 s |
| The daemon killed (SIGKILL) with the capability's revocation on record and not in the file | refused after the restart | the same |
| A normal end: the MCP server's 20 s | 19.96 s; with `broker run` 19.97 s | 19.93 s; 19.93 s |
| The caller killed; the daemon told to stop | the server ends at once | the same |

## Each repair removed

18 changes that take one repair back, one at a time: **17 make a test fail.** The list is [here](data/sandbox-trials-2026-12-26/breaks.txt). The one not noticed puts an entry into memory just after the gate is released instead of
before. No test stops there. The code's order is right.

## What publishing needs

1. **A merge with `main`.** It moved on to `5db559e` (Sandbox pull request 31). The code merges without a conflict. Four notes conflict: the Build Log, the note of I9, the list of decisions and `_manifest.json`.
2. **Three sentences.** The Build Log and ADR-088 say "not published". ADR-088 says that only starts with a fence wait for a slow fence file, but every start of `broker exec` does; that is older than the repair.
3. **One decision of the owner:** the Build Log tells that a script once started the real `brokerd` with the user's own directory. It is harmless, and it would be public.

The [ninth request](sandbox-authority-ninth-request.md) says this to Sandbox's session.

## The published commit

[Pull request 33](https://github.com/Marioiubas/sandbox/pull/33) ends at `169912af`. It is `e0d1d84` with three changes to the code, merged with `main` at `126c2ca`. The three corrections above are in it, and the note about the
mishap is out.

**It holds on Linux too. From this side nothing speaks against merging it.**

| | Result |
|---|---|
| The whole suite, in two halves at once | 856 passed, **1 failed**, 4 ignored. The one is the same as before and passes three times when it is not run as root |
| clippy, also with the gVisor feature; fmt; `brokerd`'s 209 library tests three times | clean; 3 of 3 pass |
| T19 | Refused, and the server never started, in two runs. In a first run the trial's lock came 24 ms too late, so it showed nothing |
| T20, T21, the second revocation, the capability, the fence's slow file, all four ways to end | As in `e0d1d84` |
| **New:** a start without a fence, for another workload, while a fence's file is slow by 5 s | 6.14 s in `00c5bc8` and `e0d1d84`, now 1.32 s |
| The same for the workload that gets the fence | It is let in while the fence is not on file, and ends as `superseded` if it still runs then. That is as if it had come first |

The author read the changes after `e0d1d84`. The [AI review](ai-review-sandbox-fifth-repair.md) was of `e0d1d84`; it was not repeated. Sandbox names a further AI review of these changes. Its public checks could not be seen from here at that time.
Output: [trials](data/sandbox-trials-2026-12-26/pull-request-33.txt).

### Four more commits: `eb70709`

At `169912a`, GitHub's tests failed on both versions of macOS. The fault was in the new test, not in the program. Pull request 33 then went on to `eb707098d1a7d7714502325b2ef9e57420c8f993`, and **all of its checks on GitHub are green
there** (seen on 2026-12-26).

| Read and run here | Result |
|---|---|
| The whole difference to `169912a` | The macOS backend of the launcher, two test files and notes. **Nothing in the daemon,** so no model of its own is needed |
| fmt; a build of the workspace; clippy for the launcher and the conformance tests | clean |
| Conformance tests `m15_leases`, `m17_ending`, `m17_over` | 3, 4 and 10 passed, 0 failed |
| All tests of the launcher | 65 passed, 0 failed, 1 ignored |

The whole suite was not repeated here. GitHub ran it. The macOS code was read and not run.

**The owner merged pull request 33 on 2026-12-26:** `main` is at `1252ed7e3210476b10f244002d44d34f72f7ea9c`, whose files are those of `eb70709`.

## Limits

- **Not run here:** macOS, KVM, a real gVisor guest, cvc5, real cgroup controllers. Sandbox reports macOS results; Chronos did not repeat them.
- Delays were placed. How often the faults happen by themselves is not known.
- T1 to T18 were not repeated by hand. The suite covers them.
- A trial of `brokerd.pid` with a locked log showed no difference, because the lock used does not hold a starting daemon. Sandbox's test with an exclusive lock does, and it fails without the repair.
- One machine and one kernel, debug builds.
