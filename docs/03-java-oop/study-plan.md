---
title: "Explain-back study plan"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Explain-back study plan

For every milestone, first trace an example manually, then change one rule and
predict the effect, then check the code/test evidence. Keep answers in your own words.

1. **Values and encapsulation:** explain why negative time is rejected at creation;
   show how a queue can be corrupted if its sort keys are mutable.
2. **Interfaces and polymorphism:** write two small action implementations. Explain
   how the scheduler can invoke both through the same contract.
3. **Composition and responsibility:** contrast scheduler ownership with exposing
   a queue. State which class should know how a demo formats output.
4. **Deterministic algorithms:** manually order `(10,0), (2,1), (10,2)` and insert
   another `(10,3)` from the first callback. Explain the resulting trace.
5. **Failure and testing:** distinguish budget exhaustion, callback failure, and
   invalid input. Explain why only callback failure freezes the run.
6. **Future state machines:** draw a Raft term/role transition and identify durable
   versus volatile state without writing Raft yet.
7. **Exceptions and test strength (2026-10-20 audit):** explain why
   `throwUndeclared` in the scheduler test compiles even though it throws a checked
   exception through a lambda that declares none. Then change `processed == maxEvents`
   to `processed > maxEvents` in a scratch copy, predict which test fails, and run
   it. Explain why the older zero-time-loop test could not detect that bug.
8. **Optional refactor exercise:** the scheduler encodes idle/advancing/failed with
   two booleans. Sketch an `enum` alternative and argue which is easier to defend.
   Do not merge it unless it makes an invariant clearer.

Record what you could and could not explain in the [journal](../07-journal/index.md).
Professor approval of Java 25, dependencies, and AI use is unconfirmed.

[Learning objectives](learning-objectives.md) · [Defense questions](../10-presentation/defense-questions.md)
