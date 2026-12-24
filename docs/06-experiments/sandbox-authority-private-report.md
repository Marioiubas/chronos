---
title: "Private report: Sandbox's audit log and its behaviour can disagree"
type: reference
status: draft
created: 2026-12-24
updated: 2026-12-24
tags: [chronos]
---

# Private report: Sandbox's audit log and its behaviour can disagree

**For the owner only.** Sandbox is public, and it is a security boundary. Do not paste this into an issue or a pull request there before
you have decided about the repair ([ADR-0070](../05-decisions/0070-sandbox-authority-campaign.md), answer 3). No repair is proposed here: that is for
Sandbox's maintainer.

**In short:** revoking an attempt, renewing a lease and ending an attempt each change two places, and Sandbox can stop between them. Then its log
says one thing and the attempt does another. One case needs no fault at all.

Version: `main` at `b5bd38c9d4ff192a63aa691b94394acd7ed85af7`, debug build (`cargo build --locked`), Linux x86_64, bubblewrap 0.9.0.

**Update:** T1 to T4 and T6 are repaired in the local commit `5b294e4`, and it holds on Linux ([EXP-0080](EXP-0080-sandbox-repair-linux.md)). That record also has two new
findings, T7 and T8.

## What happens

| | Event | What happens | Seen |
|---|---|---|---|
| T6 | An attempt is revoked just after it exits, while its outputs are being hashed. **No fault** | `broker revoke` exits 0. The attempt is then reported `succeeded` with its outputs | 3 of 3, with a 150 MB output |
| T1 | The revocation file cannot be replaced, for example because the disk is full | The caller gets an error, the log says `session.revoked`, and the attempt runs on to `succeeded` | 3 of 3 |
| T2 | `brokerd` is killed at that moment | The log says `session.revoked`. After a restart the same attempt can start again and succeeds | 3 of 3 |
| T3 | The audit log cannot be written during a renewal | The caller gets an error, the log has no `lease.renewed`, and the lease is longer all the same. The attempt ran 16 to 17 s longer | 4 of 4 |
| T4 | The audit log cannot be written when an attempt ends | The caller gets `succeeded`. No `session.stop` row exists, and `broker audit verify` finds nothing wrong | 4 of 4 |
| T5 | The audit log cannot be written during a revocation | The revocation is refused, and the attempt runs to its end | 1 of 1 |

**Impact.** A scheduler can accept the outputs of an attempt it revoked (T6). An operator who reads the log can believe that something was stopped
when it was not (T1, T2). A scheduler that believes the renewal failed can start the workload on a second host while the first still runs (T3; that overlap was not
tried). In no trial did anything leave its sandbox, and no attacker is needed for any of them. Whether an attempt could cause one on purpose, by filling the
disk or by writing very large outputs, was not tried.

## Which promises this touches

| | Sandbox's own words | Where in the code (`code/crates/brokerd/src/`) |
|---|---|---|
| T6, T1, T2 | ADR-063: "no `succeeded` follows a `session.revoked` that covers it", and "a scheduler that revoked an attempt must not commit that attempt's outputs" | T6: `server.rs:404` looks for a revocation, `exec/ending.rs:90` hashes afterwards. T1, T2: `revocation.rs`, row first, then the file |
| T3 | ADR-071: "every renewal is a `lease.renewed` row" | `lease.rs`: the lease in memory first, then the row |
| T4 | ADR-060: the evidence digest is on the `session.stop` row | The error of writing that row is ignored |
| T5 | Follows from I9, record first, then act | A question, not a contradiction |

## Reproduce T6

```sh
# The request declares {"path": "out"} as an output and runs:
#   sh -c 'truncate -s 150M out'
broker exec --request a1.req --result a1.res &
# As soon as the file exists and the command has ended:
broker revoke --workspace ws --workload wl --attempt a1     # exit 0, "running sessions in scope are ending"
wait; cat a1.res                                            # "state": "succeeded", with the digest of out
```

T1 and T2 need `strace` on `brokerd`: `-e inject=rename:error=ENOSPC:when=1` for T1, `-e inject=rename:error=EIO:signal=KILL:when=1` for T2. For T3 to T5 a second
program holds the lock of `audit.db` (`BEGIN IMMEDIATE`), or its small disk is full.

## Questions for the maintainer

1. Are T1, T2, T3, T4 and T6 defects, or is some of it intended?
2. T5: must a running attempt be stoppable when the log cannot be written? "Record first" and "always stoppable" cannot both hold then.
3. Should the caller be told, after an error, whether the change happened?

## What is not known

- How often any of this happens. The faults were placed by hand, and T6 used a large file and a slow debug build.
- Whether the same holds on macOS.
- The [model](EXP-0079-sandbox-authority-model.md#predictions-nobody-has-tried) predicts more cases that nobody has tried. They are left out here.
- Nobody has reviewed this independently. Claude Code ran the trials and wrote this report.
