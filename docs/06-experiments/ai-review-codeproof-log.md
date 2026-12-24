---
title: "AI review of the CodeProof log campaign, and the answers"
type: experiment
status: verified
created: 2026-12-24
updated: 2026-12-24
tags: [chronos]
---

# AI review of the CodeProof log campaign, and the answers

**The reviewer was an AI agent that wrote neither side** ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It started without the author's conversation and read the code and the data before the
conclusions. Its [report](data/ai-reviews-2026-12-24/codeproof-log.txt) is kept as it was written. The answers below are the author's.

**Its verdict:** the conclusions may stand **with corrections**. The 330 runs, the five causes and "17 of 1,500" hold. It repeated the takeover trials and got 22 of 1,500.

## Findings and answers

"Checked" says how the author verified the finding. The runs on the real program used rc.5 (`17f3220`, built here, `ca910e10…`) with `strace`, without the harness.

| | Finding | Checked | Answer |
|---|---|---|---|
| R1, medium | `l4` passes when a killed writer with an earlier clock leaves an `INVALID` log that refuses everybody | Real program, 3 of 3. Model the same. 50 of 578 runs filed under `none` in `log-clocks`, recounted | **Right.** Repaired in the next model and harness. The rc.5 model is fixed and stays as it is |
| R2, medium | The model creates the log with its first entry; CodeProof creates it before. After a kill in between, `verify-log` exits 0, not 2 | Real program, 3 of 3 | **Right.** It is an error of the model (kind 1) too. EXP-0078 corrected |
| R3, medium | The harness made cause 5 by writing half and then killing. The report did not say so. Any failed write does it | Real program: a write that hits a file-size limit leaves half an entry, and then nothing works | **Right.** The report, EXP-0077 and EXP-0078 corrected. The cause is wider than described |
| R4, low | Cause 4 breaks a rule that CodeProof's threat model states without exception | Read | **Right.** Cause 4 is proposed as kind 4 |
| R5, low | `CPL-1` does not say that the threat model lists this race as a residual | Read | **Right.** Added to the entry |
| R6, low | "Contradicts" is too strong for 0 of 300; the trials name no binary, host or date | Computed: 3.3% at that rate | **Right** about the word; corrected. The binary and the machine stand in EXP-0078's limits, not in the data file |
| R7, low | 20 scenarios were untried, not 23 | Counted | **Right.** Corrected in EXP-0077. The campaign file is fixed and keeps its sentence |
| R8, low | Of 3,868 "agree", 1,228 are checks | Compared all 330 again and counted: 1,228 checks, 2,640 others | **Right.** Noted beside the table |
| R9, low | An append can exit 2 although its entry is logged, and no check looks | Real program with an injected `fsync` error: exit 2, `VALID: 2 entries` | **Right.** Listed as left out. A question for CodeProof |

## What changes

- **No verdict of the 330 runs, no prediction and no data file.**
- **"No discrepancy" is true only for logs that already have an entry.** Every scenario of the campaign starts with one.
- **For the next model** (CodeProof rc.8): `l4` also fails for an `INVALID` log that a killed writer left; the file exists before the first entry; a failed write is a fault of its own;
  a check, or a stated limit, for a logged append that exits 2.
- **For CodeProof's repair in rc.8:** cause 5 also happens without a kill, for example on a full disk.

## Limits of this review

The reviewer had no network, so it did not see the CI run or its binary. It ran 8 of 33 scenarios on the real program. Author and reviewer are both language models and can miss the same thing.
