---
title: "2026-12-26 — A harness on the real Sandbox"
type: journal
status: verified
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# 2026-12-26 — A harness on the real Sandbox

## Done

- S2 of ADR-0070: a harness in Sandbox as the draft [pull request 34](https://github.com/Marioiubas/sandbox/pull/34) ([EXP-0088](../06-experiments/EXP-0088-sandbox-authority-harness.md)). T1 to T6, T19 and T20 fail before their repairs and not after them. 168 runs here and 166 on GitHub, no discrepancy.
- Two [AI reviews](../06-experiments/ai-review-sandbox-harness.md) of it by a separate agent, and the answers.
- Sandbox pull request 33 is merged by the owner. CodeProof pull request 63 has the newest `main` merged in.
- Chronos's code did not change.

## Learned

- **A test tool needs tests of its own.** Green results said nothing about scenarios that nobody had tried yet. The reviewer tried them.
- **A repair of a test tool can be wrong too.** One of the new rules compared with a misspelled word and so never worked. A second look found it.
- **A test of the test tool can be idle.** One deliberate mistake was never made, because the word for it was looked for in a text that had been cut up. Only its missing effect showed that.
- **A false alarm is a defect.** One check could fail for a Sandbox that is right, in about 1 of 80 runs of one kind of scenario.
- **A stall of the machine is no result.** GitHub's machine stood still in two runs. The harness was right to refuse them, and wrong to call the whole job a failure.
- **A test can fail for a program that is right.** One of CodeProof's own tests removes a file and writes it again, and in between the program may take the lock.
- **Watching can change what is watched.** An open reader kept a restarted daemon from seeing its newest row.

## Next

S3 on the owner's word: predictions first, then runs nobody has tried.

## AI assistance

Claude did this work and wrote this entry. The reviews were made by an AI agent too. No person has reviewed it.
