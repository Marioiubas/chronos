---
title: "2026-12-31 — A repair request for IntelligenceOS"
type: journal
status: verified
created: 2026-12-31
updated: 2026-12-31
tags: [chronos]
---

# 2026-12-31 — A repair request for IntelligenceOS

## Done

- The owner accepted [ADR-0076](../05-decisions/0076-intelligenceos-control-campaign.md) with all recommended answers.
- A repair request with 18 tests, outside this repository because the faults are not public yet. At `209ae9f` 13 tests fail and five guards pass, three times out of three (Linux x86_64, Rust 1.97.0).
- Small trial repairs in a scratch copy: all 18 pass, three times out of three, and IntelligenceOS's own 150 tests pass too. IntelligenceOS itself was not changed.
- No code of Chronos changed.

## Learned

- **A race can be tested without luck.** The program checks a file that the evidence is bound to. If that file is a pipe, the program waits there until the test has done its part. Both races then show every time, and not in a third of the rounds.
- **Trying a repair finds its trap.** The obvious repair of one finding would have blocked a legitimate case. Now a guard covers it.
- **A new guard can be wrong too.** Mine used a flag that does not exist, and failed on both versions. A guard counts only after it was seen to pass on the old code and to fail on a bad repair.

## Next

The owner passes the request on. Chronos tests the repaired commit on Linux.

## AI assistance

Claude Code wrote the tests and the request. No other agent has reviewed them.
