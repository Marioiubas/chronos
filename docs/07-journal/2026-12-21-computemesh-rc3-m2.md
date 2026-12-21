---
title: "2026-12-21 — Model revision 2 of rc.3 for E6-2 (ADR-0054)"
type: journal
status: verified
created: 2026-12-21
updated: 2026-12-21
tags: [chronos]
---

# 2026-12-21 — Model revision 2 of rc.3 for E6-2 (ADR-0054)

## Intent

Fix E6-2, a model error, as ADR-0052 §7 asks: a new model version, an ADR and a
contract.

## What was done

- **ADR-0054 drafted** (`4bb193b`). The owner said "Build ADR-0054", which is
  recorded as acceptance of the draft. Question 3 stays open.
- **Built at `8694d2c`:**
  - the model `computemesh-1.3.0-rc.3+m2`, whose s1 also judges the replicas
    a coordinator restart stopped;
  - `predict ... model=NAME`;
  - the `expect=exercised` contract mode;
  - eleven new or changed tests.
- **One draft claim was wrong.** `compare` checks the scenario file's SHA-256,
  so an m2 copy of a file would not compare with E5's observations.
  `model=NAME` keeps the file. The ADR's as-built section records this, and
  that the refusal exits 1, not 2.
- **[EXP-0059](../06-experiments/EXP-0059-computemesh-rc3-m2.md):**
  - m2 predictions differ from m1 only in the model name and
    coordinator-restart s1;
  - 30 E5 rows change, s1 `discrepancy` → `agree`, and nothing else does;
  - the contract is met, and refused under m1.

- **Question 3, "Tighten harness s1".** Harness `d54a11d` on #17. The first
  rule (ended processes or restarts) missed `replica-worker-kill`, whose
  replica outlives its killed worker. Counting a replica placed again fixed
  that. All seven scenarios agree with m2, locally and in CI run 50853802339
  (22 of 22 checks pass).

## Evidence

- `cargo test --release` in `rust/`: 668 + 82 parity, all pass. Clippy is
  clean.
- 35 manifests verify.
- `java tools/Chronos.java verify`: PASS, complete JDK-only verification
  (OpenJDK 25.0.5.1, Linux 6.18.44). Java code is unchanged.

## AI assistance

Claude drafted the ADR, the code, the tests and the notes. The student should
be able to explain these design choices:

- why m1 is kept;
- why a restart deadline starts at the first worker with room;
- why a new contract mode was needed.
