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

**v0.1 through v0.4 are complete.** Last verified revision: `6e9483a` on Eclipse
Temurin 25.0.4.1+1.
- `verify` passed with 124/124 tests, the architecture check over 33 sources, and
  seven demo fixtures.
- The mutation probe killed 127/127 non-equivalent mutants.
- The partition experiment EXP-0002 ran 80 times with no minority commit.

See [status](../01-project/status.md), [ADR-0009](../05-decisions/0009-replication-recovery-partitions.md),
[EXP-0009](../06-experiments/EXP-0009-raft-replication.md),
[EXP-0002](../06-experiments/EXP-0002-majority-partition.md), and the
[v0.4 journal](../07-journal/2026-10-20-v0.4-replication.md).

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
java -jar build/chronos.jar replicate
java -jar build/chronos.jar partition minority-leader
```

Other demos:
- `flood` (optionally with `seed=… jitter=… loss=…`);
- `raft` and `partition majority-leader` (both also take those options);
- `ordering`.

Use a full JDK 25 or newer. Refer to [setup](../01-project/setup.md).

## Working method that proved useful

For each milestone:
1. Write the ADR first.
2. Make focused commits: decision, code, tests, notes. Check that each code
   commit is green on its own (a clean worktree helps).
3. Run `verify` on a clean commit.
4. Run a mutation probe of single-edit mutants with a control copy, re-running
   earlier mutants as regression. Add tests for every survivor, and record
   equivalent mutants with a reason. Remove redundant code that an equivalent
   mutant exposes.
5. Check golden masters by hand against the written rules.
6. Do not edit the working tree while a probe runs, because each mutant copies it.
7. Write an experiment record, a journal entry, and status, then push.

## Next step: v0.5 (Swing/AWT laboratory)

Planned in the [backlog](backlog.md). Write an ADR first, covering:
- the read model the UI consumes (built from `TraceEvent`s in `visualization`,
  testable without Swing);
- how UI commands enter the simulation at explicit logical boundaries;
- Event Dispatch Thread rules;
- headless parity: the same scenario and inputs give the same trace with or
  without the UI.
