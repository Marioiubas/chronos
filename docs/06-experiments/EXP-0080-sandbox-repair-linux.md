---
title: "EXP-0080 — Does Sandbox's repair of T1 to T6 hold on Linux, and in the model? (ADR-0070)"
type: experiment
status: verified
created: 2026-12-24
updated: 2026-12-24
tags: [chronos]
---

# EXP-0080 — Does Sandbox's repair of T1 to T6 hold on Linux, and in the model? (ADR-0070)

**Private.** The repair is a local commit that is not published. Nothing here goes to Sandbox's public repository until the owner decides
([ADR-0070](../05-decisions/0070-sandbox-authority-campaign.md), answer 3).

## Question

Sandbox's session repaired T1, T2, T3, T4 and T6 on a Mac and asked for a test "under a new model name, on Linux first". Do the trials now end
as its ADR-076 says? Does a model of the repaired commit keep every promise? Is anything still wrong?

**Answer:** the five repairs hold in every trial. T5 is unchanged, as Sandbox says. No simulated schedule out of four million broke a promise. But a
**lease can still be overrun (T7)**, before and after the repair, and `broker doctor` can show too few revocations (T8).

## Kinds of result

| Kind | What it is here |
|---|---|
| Implementation tests | Sandbox's own suite, and trials by hand on the real programs, on one Linux machine |
| Simulated results | Everything about the models |

Neither is campaign evidence or an observation of production.

## Versions

| Item | Value |
|---|---|
| Repaired Sandbox | `5b294e4d905a3ffe57aa4fe83411f9487b05aa31`, branch `audit-agreement`, local only |
| Sandbox before | `b5bd38c9d4ff192a63aa691b94394acd7ed85af7` |
| Chronos | `a7e10de`, clean tree, Rust 1.97.0 |
| Machine | Linux x86_64 container, 4 cores, run as root, bubblewrap, no KVM |

## Sandbox's own checks on Linux

| Check | Result |
|---|---|
| `cargo test --workspace --no-fail-fast --locked` | 692 passed, **4 failed**, 4 ignored |
| clippy with `-D warnings`, fmt | clean |
| KVM, cvc5 gates, Sandbox's CI | **not run** |

The four failures come from this container, and the commit before the repair fails the same four:

- Three `git` tests (`m1_git` b2 and b3, `m2_learn` c1) fail because this machine signs every commit. With a plain git configuration they pass.
- `i1_the_daemon_is_not_dumpable` fails because root may read any process. It was **not run** as another user.

## Trials by hand

Debug builds unless noted.

| | What happens now at `5b294e4` | Runs |
|---|---|---|
| T1 | `revoke` exits 0, the attempt ends `cancelled/revoked`, and stays refused after a kill and a restart | 3 of 3 |
| T2 | After the restart the attempt is `refused/revoked` | 3 of 3 |
| T3 | The renewal fails, and the attempt ends when the old lease does | 3 of 3, one with a full disk |
| T4 | `error/broker_unavailable`, no outputs | 3 of 3, one with a full disk |
| T5 | Unchanged: the revocation is refused, the attempt succeeds | 1 of 1 |
| T6 | `cancelled/revoked`, no outputs | 3 of 3 |
| T6 with a revocation for 1 second that runs out during the hashing | `cancelled/revoked`. The old build: `succeeded` | 3 of 3 |
| T1, and the attempt is requested again while the file still cannot be written | `refused/revoked` | 3 of 3 |

A renewal, a revocation and an end without a fault work as before.

### T7: a lease is not enforced while the daemon is busy or waits for its log

**Corrected after the [AI review](ai-review-sandbox-authority.md), 2026-12-24:** the cause is wider than this section says. One waiting thread can be enough, and inputs hashed at the start do it too.

Sandbox's ADR-071 promises that nothing of a leased attempt runs "after `lease_expires_at` plus kill latency (250 ms tick, then teardown)".
The table shows how long after the end of its lease the attempt still gave a sign of life.

| | Situation | Old | Repaired | Control |
|---|---|---|---|---|
| a | Four attempts have 400 MB outputs hashed at once, debug build | 6.1 s, 6.7 s | 5.3 s, 6.2 s | 3 attempts: 0.2 s and −0.1 s |
| a | The same with 4,000 MB, **release build** | not run | 0.9 s; 1.5 s with a revocation, which itself took 3.8 s | 3 attempts: 0.1 s |
| b | Four revocations wait for a log that another program holds | 1.9 s | 1.8 s; release build 1.6 s | 2 revocations: 0.0 s |
| c | The log is held just after an attempt's `session.start` row | 2.3 s | 2.5 s, 1.8 s, 2.0 s | log free: 0.2 s |

- **Cause of a and b.** Outputs are hashed, and operator requests wait for the log, on the threads that also run the lease check. There is one per core
  (`brokerd/src/main.rs:48`). When all are taken, no lease is looked at and no revocation takes effect.
- **Cause of c.** The attempt already runs when its `session.ready` row is written. The loop that watches the lease starts after that row
  (`session/launch.rs:313` and `:344`), which may wait up to 5 seconds.
- **Who can cause it.** In a, the attempts choose how large their outputs are. Four on this machine were enough, and larger files make it longer.
- **Why it matters.** A scheduler that trusts the lease starts the workload on a second host. Then two run at once. That overlap was not tried.
- **It is older than the repair**, which made none of it worse.

c came out of the random search below. For a, the scenario `untried-daemon-stands-still` of [EXP-0079](EXP-0079-sandbox-authority-model.md) had shown what a pause of the daemon does,
but the pause is put in by hand there, so it did not show the cause. (Corrected.)

### T8: `broker doctor` can report too few revocations

After a revocation whose file could not be written, `broker doctor` says "revocations: 0 in force", in 3 of 3 runs, although the daemon enforces it. The
command reads the file itself (`broker-cli/src/cmd/doctor.rs:112`) and cannot see what only the daemon knows. Only the repaired version can get into
this state. It is a wrong display, not a missing protection.

## The model of the repaired commit

`sandbox-authority-5b294e4` follows Sandbox's source at that commit. The first model stays as it was: its 62 traces and reports are byte for byte those
of EXP-0079.

- **Seven repairs, each can be switched off.** Without any one of them a check fails.
- **One new check, `b16`,** for this model only: no attempt succeeds that was revoked, on record, between its `session.start` row and its result, even if the
  revocation has run out.
- **40 scenario files,** 20 seeds each, all with one outcome per file: [`results.csv`](data/exp-0080/results.csv).

| Scenarios | First model | Repaired model |
|---|---|---|
| T1, T2, T3, T4, T6 | fail | **pass** |
| T5 | `b10` | `b10` |
| T7c | `b6` | `b6` |
| Four predictions of EXP-0079: capability not stored, ended between row and file, grant during a revocation, revocation lost when the clock jumps | fail | **pass** |
| The daemon stands still | `b6` `b11` | `b6` `b11` |
| macOS, killed before the caller knows the session | `b14` | `b14`, which Sandbox names as a limit |
| A renewal's answer is lost | `b11` | `b11`, which the scheduler can avoid |
| Eight new ones for ADR-076 | cannot run them all | **pass** |

### A search for a schedule that breaks the repair

A generator draws attempts, commands and faults. **4,000,000 schedules, seeds 0 to 3,999,999: no promise was broken.** The search leaves out a daemon that is late to
look at a lease, because that is T7.

- **It can find things.** The first model fails in the first ten seeds, and each missing repair is noticed within 1,200.
- **It is a search, not a proof.** It covers one host and the faults that the model knows.
- **It missed a broken promise** (added after the [AI review](ai-review-sandbox-authority.md)): an approval can be granted to a revoked attempt whose revocation has run out. The model does the same, but no check looked.
  Fences that fall, a caller that dies and MCP servers are never drawn. The 71 "predictions" in the data are results of the model, not predictions fixed before the runs.

```sh
CHRONOS_FROM=0 CHRONOS_DRAWS=1000000 cargo test --release --lib no_drawn_schedule
```

### What the search corrected on our side

It first reported failures that were ours. Each correction has a control that must still fail.

- **The model was wrong once.** A start without a fence freed a lock that a revocation held. The source cannot do that.
- **The checker guessed in two ways,** each in a few of a million schedules. It took the wrong one of two attempts with the same name for a grant. And it let an expired
  revocation count again when the clock was set back after Sandbox had already decided, once for a start or result and once for a grant.

## Data

[`data/exp-0080/`](data/exp-0080/): 71 predictions, 9 runs with traces, and the table. All 80 manifests pass `verify-evidence`.

## Limits

- **The trials' scripts and logs are not committed.** S2 has to repeat them from a committed harness.
- **One machine.** Linux as root in a container. Sandbox's session tested macOS; I did not.
- **Whoever wrote the second model knew the repair and its description.** Agreement shows that the rules suffice, not that they are right.
- **No person has reviewed** the repair, the model or this record.

## AI assistance

Claude ran the tests and trials and wrote the model, the search and this record. Another Claude session wrote the repair. The student should be able to explain why a
timer that shares its threads with slow work is not a deadline.
