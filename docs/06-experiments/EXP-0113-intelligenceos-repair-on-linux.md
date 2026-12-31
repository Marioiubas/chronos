---
title: "EXP-0113 — IntelligenceOS's repair, tested on Linux (ADR-0076)"
type: experiment
status: verified
created: 2026-12-31
updated: 2026-12-31
tags: [chronos]
---

# EXP-0113 — IntelligenceOS's repair, tested on Linux (ADR-0076)

## Question

[ADR-0076](../05-decisions/0076-intelligenceos-control-campaign.md) says that IntelligenceOS repairs T1 to T10 before a model is built. Does the repair at `763883e26bed39a7af28372f19205605b04f5261b9b2adbf150bf7462b7edc0d` ([pull request 21](https://github.com/Marioiubas/intelligenceos/pull/21), a draft) hold on Linux?

**Yes, since `297a85b`.** At `763883e` it held for all ten faults as they were reported and left two gaps. Both are repaired at `297a85ba31d84619ab204c459192abc187ff2ed6c83e3de12ebad72819c07784` ([below](#after-the-second-request)).

**The two gaps:** One gap concerns T4 and matters. The other concerns T3 and is small. Both got a failing test and a request. They are described [below](#the-two-gaps).

These are tests of a real program on one host, with a stand-in for the model server. They are no observation of a system in use, and they accept nothing.

## Method

The commit was exported into an empty folder and built there with its own lock file. The 18 tests of the request are in it, byte for byte unchanged. Then I repeated the trials by hand that had found the faults, and read the change of the program.

- **Environment:** Linux x86_64, Rust 1.97.0, four cores, release build.
- **Before the repair** means `209ae9f`.

## Results

| What | Before the repair | At `763883e` |
|---|---|---|
| The 18 tests of the request | 13 fail, 5 pass | 18 pass, three times out of three |
| All tests of IntelligenceOS | 150 of 150, without the request's | 181 of 181, no test ignored |
| Formatting and clippy | clean | clean |
| First race, 250 rounds with two programs at once, two seeds | wrong in 80 and 74 | 0 and 0 |
| Second race, the same | wrong in 200 and 195 | 0 and 0 |
| 300 deployments killed at a random moment | not compared | none that was reported as recorded is missing |
| 360 first writes to a new ledger by six programs at once | 3 errors | 0 errors, but nothing was changed for this |
| A really full disk, 40 requests | not compared | none reached the model |
| Ledgers after every trial | intact | intact |

**Two decisions of the owner are in it.** The gateway refuses a request that it cannot record. An evaluation of a part of the data never counts as a pass.

**The two gaps** were found by asking what the new code does in cases that my own tests had left out. Three new tests show them, three times out of three; a fourth is a guard and passes. With small trial repairs in a scratch copy, all 185 tests pass.

## The two gaps

- **T4, a result that comes back.** One unchanged CodeProof report was read while its check failed, then while it passed, then while it failed again. The third reading was "already recorded as #2", and the gate passed. The same with a NeuralSurgeon run read with `--fail-on warning`, `error`, `warning`. The repair had put the result into the record's identity, so the third record was equal to the first one.
- **T3, no log.** Rust's `eprintln!` panics when standard error cannot be written. The gateway's log was on the same full disk as its ledger, and 13 of 40 requests ended with a closed connection instead of a 503. Nothing was sent without a record.

Also seen, and not repaired: while another program holds the ledger's write lock, requests wait one after another, about five seconds each. Of eight at once the last got its 503 after 40 seconds, and `/healthz` answered after 35. THREAT_MODEL.md now says to treat a slow answer as a failure.

## After the second request

IntelligenceOS repaired both gaps, and found and repaired one more place with the first gap by itself. Tested again at `297a85b`, in a new folder, in the same environment:

- **All 192 tests pass,** none ignored. The 18 and the four new ones are in it unchanged. These two test files passed three times out of three. Formatting and clippy are clean.
- **Both races again,** two seeds with 250 rounds each: 0 wrong.
- **Both gaps are closed** in my trials by hand, and so is the third place, which still showed the gap at `763883e`.
- **New trial:** eight programs read one report at once, and its result changed 60 times. The ledger has exactly 60 records for it.
- **The other trials were repeated** (killed programs, first writes, a full disk, a wrong clock, a ledger that cannot be read or written) and hold.
- **IntelligenceOS's CI is green** on this commit.

**Merged on 2026-12-31** as `f9a021bb3a5efcef585e1a9a177a56fe3512d435c8e86ddb14c83637aa9f9498`, on the owner's word. Its files are those of `297a85b`.

## Limits


- **My 18 tests did not cover the two gaps.** They change each result once and never back, and they make the ledger fail but not the log.
- The trials with a full disk used a small file system in memory, not a real disk.
- No macOS, no real model server, no test of the Studio. One IntelligenceOS test does nothing without a real ComputeMesh and still counts as passed.
- 250 rounds without an error are no proof that a race is gone. The reason to believe it is that the check and the record are now one transaction.
