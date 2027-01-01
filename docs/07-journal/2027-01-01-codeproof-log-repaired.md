---
title: "2027-01-01 — CodeProof's repairs hold"
type: journal
status: verified
created: 2027-01-01
updated: 2027-01-01
tags: [chronos]
---

# 2027-01-01 — CodeProof's repairs hold

## Done

- [ADR-0077](../05-decisions/0077-codeproof-log-repaired.md): a model of CodeProof 1.0.0-rc.14's log, 82 predictions, a campaign file, then 820 runs on the real program ([EXP-0121](../06-experiments/EXP-0121-codeproof-log-repaired-campaign.md)). 819 are as predicted, and one could not be judged.
- An AI agent that wrote neither side [reviewed it](../06-experiments/ai-review-codeproof-log-repaired.md). It found one promise that CodeProof does not keep. I repeated that.
- The regression corpus has 38 entries. All four of CodeProof's have a fixed side.
- A [report](../06-experiments/codeproof-log-repaired-report.md) for CodeProof is ready.
- Eight old draft pull requests in ComputeMesh are closed, on the owner's word. Their branches stay.

## Checked

On the tree of this commit, Linux x86_64: `cargo fmt --check` and `cargo clippy -D warnings` clean; `cargo test --release` 1,184 passed, 0 failed, 10 ignored (they write files or take long); `corpus-check` 38 of 38;
`java tools/Chronos.java verify` passed with 788 tests. An earlier run that day had one failure: a new scenario file lay in the closed set of EXP-0078. The file moved; the test did not change.

## Learned

- **A model cannot break a promise that it does not know.** I copied "stops nobody on the same host" into the ADR and the model has no hosts. Every word of a promise needs its place in the model, or a line under "not looked at".
- **A passing example must reach the repair.** The fixed side of `CPL-2` passed, because its fault came after the repaired step. A test now asks for a sign of the repair in each entry.
- **Tell of the controls that failed to see something,** and not only of the ones that took their place.

## Next

The owner pastes the report. ComputeMesh 1.7.0 follows, for the restart fault C1-1.

## AI assistance

Claude Code wrote the model, the harness and this record. Another AI agent wrote the review. The owner decided to start the test.
