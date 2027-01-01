---
title: "2027-01-01 — A harness for how IntelligenceOS decides"
type: journal
status: verified
created: 2027-01-01
updated: 2027-01-01
tags: [chronos]
---

# 2027-01-01 — A harness for how IntelligenceOS decides

## Done

- W2 of [ADR-0076](../05-decisions/0076-intelligenceos-control-campaign.md): a harness that runs the real IntelligenceOS, as the draft pull request [IntelligenceOS#23](https://github.com/Marioiubas/intelligenceos/pull/23) ([EXP-0115](../06-experiments/EXP-0115-intelligenceos-control-harness.md)).
- 68 scenarios at two commits, 10 runs each: no difference from the model.
- 97 damaged copies of the program: 93 are caught, and the other four are explained.
- An [AI review](../06-experiments/ai-review-intelligenceos-harness.md) in two looks, and the corrections it asked for.

## Learned

- **Tests that all pass say little about what they would miss.** The first 45 scenarios all agreed. Then the reviewer took out 14 more safeguards, and 13 of these went unnoticed.
- **A tool must not drop what it does not understand.** The first version left out parts of a scenario without a word, and then a check blamed the program.
- **The witness needs other evidence than the driver.** At one place both trusted the same thing, and a fault that came one read too late went unnoticed.
- **The real program found an error of the model.** The time of a record is taken before the program waits for its turn to write. The model took it after. No scenario of W1 held a program exactly there.
- **A list of what is not tried is a result.** No copy tries that a record never holds the content of a request. That is now written down instead of assumed.

## Next

The owner decided the same day to go on with W3, the predictions. The corrected models came first ([EXP-0116](../06-experiments/EXP-0116-intelligenceos-record-times.md)). The harness's CI is green.

## AI assistance

Claude Code wrote the harness and this record. Another AI agent reviewed it. The owner decided to build it.
