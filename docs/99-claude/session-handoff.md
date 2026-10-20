---
title: "Current session handoff"
type: reference
status: verified
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Current session handoff

## Current state (2026-10-20)

**v0.1, v0.2 (with v0.2.1), and v0.3 are complete.** Last verified revision:
`757d184` on Eclipse Temurin 25.0.4.1+1:
- `verify` passed with 89/89 tests, the architecture check over 28 sources, and
  four demo fixtures;
- the mutation probe killed 71/71 non-equivalent mutants.

See [status](../01-project/status.md), [ADR-0008](../05-decisions/0008-timers-and-raft-elections.md),
[EXP-0008](../06-experiments/EXP-0008-raft-elections.md), and the
[v0.3 journal](../07-journal/2026-10-20-v0.3-raft-elections.md).

**Standing authorization ([provenance](../01-project/provenance.md)):** progress
through roadmap milestones independently and push the work branch
`claude/blissful-gates-63nq3i`. Each milestone is verified and recorded before the
next. Not authorized: merging to `main`, force-pushing, releases, visibility changes.

**Hosted CI is unavailable** (GitHub account Actions spending-limit block).
Verify in the session.

**Cloud sessions:** the base image has only JDK 21. Fetch Temurin 25 into scratch
space from the Adoptium API, verify its SHA-256, and never commit it.

## Build and verify

```sh
java tools/Chronos.java verify
java -jar build/chronos.jar raft
```

Other demos: `flood` (optionally with `seed=… jitter=… loss=…`) and `ordering`.
Use a full JDK 25 or newer. Refer to [setup](../01-project/setup.md).

## Working method that proved useful

For each milestone:
1. Write the ADR first.
2. Make focused commits: decision, code, tests, notes.
3. Run `verify` on a clean commit.
4. Run a mutation probe of single-edit mutants with a control copy, re-running
   earlier mutants as regression. Add tests for every survivor, and record
   equivalent mutants with a reason.
5. Check golden masters by hand against the written rules.
6. Write an experiment record, a journal entry, and status, then push.

## Next step: v0.4 (replication, recovery, partitions)

Planned in the [backlog](backlog.md). Write an ADR first, covering:
- log replication with `nextIndex`/`matchIndex`, the consistency check,
  truncation, and commit only by current-term majority;
- a state machine fed by applied entries;
- recovery that keeps durable state and resets volatile state;
- dynamic partitions;
- client commands as scenario input;
- log-matching, leader-completeness, and state-machine-safety monitors;
- the partition experiment [EXP-0002](../06-experiments/EXP-0002-majority-partition.md).
