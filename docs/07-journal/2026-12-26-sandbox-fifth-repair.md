---
title: "2026-12-26 — T19 to T21 are repaired"
type: journal
status: verified
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# 2026-12-26 — T19 to T21 are repaired

## Done

- Sandbox's private commit `e0d1d84` tested on Linux ([EXP-0086](../06-experiments/EXP-0086-sandbox-fifth-repair-linux.md)): T19 to T21 are gone, and nothing that was tried got worse. A trial merge with today's `main` passes too.
- An [AI review](../06-experiments/ai-review-sandbox-fifth-repair.md) by a separate agent: nothing blocks publishing. The owner has the [ninth request](../06-experiments/sandbox-authority-ninth-request.md) to paste, if they decide so.
- **GitHub's checks run again.** The owner solved the billing. `foundation` and `rust` pass on pull request 6 (`abeb677`), `foundation` and `rust-port` on this branch (`1591b2d`). These are Chronos's first results from GitHub since the block.
- Pull requests 2 and 4 are closed, by the owner's decision. Their branches stay.
- **The repair is public:** the draft Sandbox pull request 33. Its last commit, `169912a`, passes the same checks and trials. One trial of T19 showed nothing at first, because its lock came 24 ms too late; two repeats were right.

## Learned

- **Where a copy lies matters.** 67 tests failed because the trial merge was under `/tmp`, which the sandbox hides. The message named the missing file; reading it took less time than a guess would have.
- **A trial must be able to fail.** The one for `brokerd.pid` gave the same result before and after, because the lock was too weak to hold a daemon that starts. It says nothing, and is recorded as such.

## Next

The owner decides about merging pull request 33. The next model is of its last commit. Then S2.

## AI assistance

Claude did this work and wrote this entry. The review was made by an AI agent too. No person has reviewed it.
