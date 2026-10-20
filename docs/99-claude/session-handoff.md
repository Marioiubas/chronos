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

**v0.1 through v0.5 are complete.** The laboratory is verified; see
[verification](../01-project/verification.md) for the final revision and counts,
[ADR-0010](../05-decisions/0010-swing-laboratory.md),
[EXP-0010](../06-experiments/EXP-0010-laboratory.md), and the
[v0.5 journal](../07-journal/2026-10-20-v0.5-laboratory.md). Earlier: v0.4
replication ([EXP-0009](../06-experiments/EXP-0009-raft-replication.md),
[EXP-0002](../06-experiments/EXP-0002-majority-partition.md)).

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
java -jar build/chronos.jar script src/test/fixtures/lab-session.script
java -jar build/chronos.jar render src/test/fixtures/lab-session.script build/lab.png
```

Other commands:
- the demos `flood`, `raft`, `replicate`, and `partition minority-leader|majority-leader`
  (with `seed=… jitter=… loss=…`), and `ordering`;
- `lab`, which needs a display.

**Checking the real window in a cloud session:** Xvfb is in the base image.

```sh
xvfb-run -a -s "-screen 0 1440x960x24" java -cp build/classes/main tools/LabWalkthrough.java build/walkthrough
```

It saves screenshots, which the `Read` tool can show, and exits non-zero if
parity fails. `render` gives a headless PNG without any display.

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
6. Run probes from a separate clean `git worktree`, so the working tree can be
   edited while they run (each mutant copies the probed tree).
7. Write an experiment record, a journal entry, and status, then push.

## Next step: v1.0 (experiment runner, charts, presentation)

Planned in the [backlog](backlog.md). Write an ADR first, covering:
- experiment definitions as data;
- revision-bound result tables;
- honest metrics in ticks, with no benchmark claims;
- Java2D charts rendered headlessly;
- the presentation's figures and a fallback plan.

Re-run EXP-0002 through the runner as the first dataset.
