---
title: "2026-12-31 — A plan for IntelligenceOS"
type: journal
status: verified
created: 2026-12-31
updated: 2026-12-31
tags: [chronos]
---

# 2026-12-31 — A plan for IntelligenceOS

## Done

- [ADR-0076](../05-decisions/0076-intelligenceos-control-campaign.md), proposed: the last campaign of Phase 3. Nothing is built.
- Trials by hand on IntelligenceOS at `209ae9f`, in a scratch directory. They are not campaign evidence. IntelligenceOS itself was not changed.
- A private report for the owner with ten findings. It is not in this repository.
- No code of Chronos changed.

## Learned

- **A ledger that loses nothing is not enough.** The records held under every kill. The findings are in the decisions made from them.
- **Three of my trials were wrong at first.** Zeros written over the ledger file gave no error, because the program still had its pages in memory. The disk that I filled also held the gateway's log, and that broke the
  gateway in another way. And a made-up report had a version that the program does not know. Each result looked plausible.
- **A race can be frequent.** Two commands started within a few milliseconds crossed in 74 to 102 of 250 rounds.

## Next

The owner's answers to the six questions of ADR-0076.

## AI assistance

Claude Code read the source, ran the trials and wrote the plan. No other agent has reviewed it.
