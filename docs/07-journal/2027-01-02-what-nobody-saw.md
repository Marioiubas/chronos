---
title: "2027-01-02 — Campaigns say what nobody saw"
type: journal
status: verified
created: 2027-01-02
updated: 2027-01-02
tags: [chronos, journal]
---

# 2027-01-02 — Campaigns say what nobody saw

## What was done

- The owner agreed that the comparison should report missing measurements. The rule is an addition to [ADR-0074](../05-decisions/0074-commit-names-of-64-digits.md#added-2027-01-02-what-nobody-saw): campaign files of version 3 list what their harness cannot see, before the runs. Anything else that is missing is a gap.
- The 15 recorded campaigns were compared again ([EXP-0124](../06-experiments/EXP-0124-what-campaigns-passed-over.md)). Nine had passed something over. No result changes.
- An AI agent that wrote none of it [reviewed the change](../06-experiments/ai-review-campaign-version-3.md), and its findings were answered.

## What I learned

- **My first version had the fault that it was made to end.** A missing exit code still passed in silence. The reviewer found that by leaving one out. Following it up showed that two recorded campaigns had never compared an exit code.
- **"Nothing to judge" can be a true answer or an excuse.** If every run of the model judged the check, it is a gap. If only some did, nobody can tell, so the command says it aloud.
- **I wrote "a test notices each" before the trial had ended.** Two of the 23 broken lines were not noticed. They are now.

## Checks run

On the tree of `1e68068`, in the cloud container (4 cores, Linux x86-64): `cargo fmt --check`, `cargo clippy --release --all-targets -- -D warnings`, `cargo test --release` (1,211 passed, 0 failed, 10 ignored), `corpus-check` (38 of 38). `java tools/Chronos.java verify` on the tree of the record's commit.

## AI assistance

Claude Code wrote the rule, the code, the tests and the records.
