---
title: "2026-12-29 — A repair request for Constellation"
type: journal
status: verified
created: 2026-12-29
updated: 2026-12-29
tags: [chronos]
---

# 2026-12-29 — A repair request for Constellation

## Done

- The owner accepted [ADR-0075](../05-decisions/0075-constellation-executor-campaign.md) with the recommended answers.
- A [repair request](../06-experiments/constellation-repair-request.md) with seven tests. At `0a79ab6` six fail, and one is a guard that passes. In a scratch copy with small repairs all seven pass.
- `CHRONOS_STARTUP_INTEGRATION.md` now says that its older rule about calibration data concerns costs.
- No code of Chronos changed, and nothing was built in Constellation.

## Learned

- **A test that passes at the faulty commit shows nothing.** The first test for T2 passed, because its graph never had two launches waiting at once. A simple chain does.
- **Try the repair before you suggest it.** The obvious one-line repair for T2 can loop for ever. That is probably why Constellation wrote the rule in question. The guard test keeps it from coming back.
- **Read a file with the program that is meant to read it.** `null` for infinity looked like a lost value. In fact Constellation's own reader refuses the whole file.

## Next

The owner pastes the request into Constellation's session. After the repair: its test on Linux, then K1.

## AI assistance

Claude Code wrote the tests and the request. No other agent has reviewed them.
