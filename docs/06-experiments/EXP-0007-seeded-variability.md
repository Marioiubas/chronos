---
title: "EXP-0007 — Seeded jitter and loss: rules, reproducibility, and test strength"
type: experiment
status: verified
created: 2026-10-20
updated: 2026-10-20
tags: [chronos]
---

# EXP-0007 — Seeded jitter and loss: rules, reproducibility, and test strength

## Question and hypothesis

Does the v0.2.1 network apply the [ADR-0007](../05-decisions/0007-seeded-variability.md)
draw rules exactly, reproduce traces for a fixed seed, and does the test suite
detect injected defects in those rules? Hypotheses:
- **H1:** outcomes equal an independent replay of the written rules.
- **H2:** the same seed gives an identical trace, and a different seed gives a
  different one.
- **H3:** every non-equivalent mutant fails `test`.

## Method and controls

- **Generator check (scratch, before integration):** SplitMix64 outputs were
  compared with the published seed-1234567 values and with the JDK's
  `SplittableRandom` (seeds 0, 1234567, −1, 42; 1000 outputs each).
- **H1:** `SeededNetworkTest.outcomesMatchAnIndependentReplayOfTheDrawRules` makes
  200 sends on one link and replays loss-then-jitter draws on a separately derived
  stream. The loss threshold is set to the first draw's value, so the `<` boundary
  is exercised.
- **H2:** unit tests plus the packaged demo
  `flood seed=42 jitter=3 loss=150`, run twice by `verify` against a recorded
  golden master.
- **H3:** 12 seeded mutants (R1–R12) plus the earlier 25 (M1–M10, N1–N15) and an
  unmutated control, run with the unmodified utility.

## Reproducibility record

2026-10-20, Claude Code cloud session, Ubuntu 24.04.5 LTS, Linux 6.18 x86_64,
Eclipse Temurin 25.0.4.1+1. Final revision `f36afa4` (clean). Commands:
`java tools/Chronos.java verify`; `java -jar build/chronos.jar flood seed=42 jitter=3 loss=150`.

## Observations

- **Generator:** all compared outputs were identical; the JDK source's mixing
  constants match.
- **Seeded demo (recorded, then checked by hand against the rules):**
  - every delay is within latency + 0..3;
  - n3 forwards to n2 and n5, but not back to n1;
  - 4 delivered × 2 draws + 2 lost × 1 draw = `draws=10`;
  - both paths to n4 and n5 were lost, so those nodes never hear the rumor.
  - Golden master SHA-256: `33f53a03894ed5c879ecd9456379d51bb2b73b3779c9889666c00a9410ae737a`.
- **H2:** repeated runs were identical; seed 43 differed from seed 42.

**H3 runs:**

| Revision | Survivors of `test` | Notes |
|---|---|---|
| `87edd72` (58 cases) | R2, R4, R5, R6, R10 | R5 and R10 caught only by the golden master |
| `b46d08c` (+ oracle and rejection tests) | R4, R6 | 200 draws never hit the loss threshold exactly |
| `f36afa4` (boundary forced) | R6 only | All 37 non-equivalent mutants killed by `test` |

R6 (skip the fixed-conditions shortcut) is **equivalent**: with zero jitter and
loss, no draws happen either way.

## Analysis and limitations

H1 and H2 are supported for these seeds. H3 is supported after two test
improvements, and the first runs rejected it.

The probe showed a general lesson. A recorded golden master detects change but
cannot say which rule broke, and boundary conditions need deliberately chosen
inputs. A uniformity check over 30,000 draws is a sanity check, not a statistical
test suite (no chi-square or PractRand). The generator is not cryptographic.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-20 | `87edd72` | 5 survivors (2 caught by `verify` only) |
| 2026-10-20 | `b46d08c` | 2 survivors |
| 2026-10-20 | `f36afa4` | Control passed; 37/37 non-equivalent mutants killed; R6 equivalent |

[Methodology](methodology.md) · [EXP-0006](EXP-0006-network-mutation-probe.md)
