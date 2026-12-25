---
title: "ADR-0072: The work branch lands in parts, the envelope first"
type: adr
status: open
created: 2026-12-25
updated: 2026-12-25
tags: [chronos]
---

# ADR-0072: The work branch lands in parts, the envelope first

**Proposed.** The owner accepts it by merging the pull request that carries it.
Numbers 0006 to 0071 are decisions of the work branch
`claude/blissful-gates-63nq3i`; they arrive with the parts below.

## Context

IntelligenceOS reads `chronos.simulation-evidence/1` on its default branch (its
pull request 12). The code that writes it existed only on the work branch: 645
commits and about 4,800 files ahead of `main` at `31d1eea`, too much to review as
one change.

## Decision

The branch lands in parts, each small enough to read or real history that was
checked when it was made. Sizes are lines at `31d1eea`: code + tests.

| Part | What a reviewer reads | Size | Needs |
|---|---|---|---|
| **1. Envelope** (this one) | The evidence checker, the `envelope` command, SHA-256, build provenance | 2,900 + 500 | nothing |
| **2a. Simulator** | Rust scheduler, virtual network, scenario files, trace and invariant reports | 3,500 + 2,100 | 1 |
| **2b. First model** | ComputeMesh's scheduler, worker leases and services as a model | 7,400 + 4,200 | 2a |
| **2c. Runs and search** | The model registry, and `scenario`, `explore`, `minimize`, `corpus-check` | 4,700 + 1,800 | 2b |
| **3. Java laboratory** | v0.2 to v1.29 as its own commits, in ten steps that end where a version was checked | 25,200 + 26,000 | nothing |
| **4. Raft in Rust** | Consensus, then the demos, experiments, laboratory and charts, checked against the Java fixtures | 34,900 + 18,300 | 2c, 3 |
| **5. Campaign formats** | Predictions, observations, comparison, campaign files, acceptance reports | 2,400 + 900 | 2c |
| **6. CodeProof model** | Its transparency log | 2,100 + 700 | 5 |
| **7. Sandbox model** | Its authority records | 4,200 + 2,300 | 5 |
| **8. Records** | The decisions, experiments and 1.1 million lines of recorded data | text and data | all |

- **What main can do after part 1:** check a `scenario` bundle and write its
  envelope. It **cannot make a bundle**: no simulator is here. The work branch
  makes them until 2c lands. After 2c, `main` runs a scenario and writes its
  envelope without the work branch.
- **A kind of file with no reader is never passed.** Charts, scenario files,
  predictions and campaign reports are read by code of later parts. Until then a
  bundle holding one does not verify and gets no envelope. That includes every
  `minimize` bundle and any `explore` bundle that kept a scenario.
- **Parts 1, 2 and 4 to 7 are taken from the branch's last state**, not from its
  history: the files are the branch's own except the few that join modules
  (`lib.rs`, `main.rs`, `app/mod.rs`, `error.rs`, `evidence/verify.rs`).
- **Part 3 is history**, and **part 8 merges the work branch itself**. Both need
  a merge commit, not a squash: records and contract fixtures name commits
  (`7a81738`, `5ed71c4`) that must stay reachable from `main`.
- **Rust uses only its standard library**, beside the Java project, which keeps
  the rule of [ADR-0005](0005-jdk-only-project.md) unchanged.

## Alternatives

- **One pull request:** the whole branch could be merged today without a
  conflict, but nobody could say they had read it.
- **History in order, the envelope when its turn comes:** it is commit 501 of
  645, after about 240,000 lines without the recorded data.
- **A first part that also simulates:** parts 1 to 2c together are about 27,000
  lines.

## Consequences

- The joining files are edited again by each part. A trial merge of the work
  branch over part 1 conflicts in exactly those five files, and the branch's
  version is the right one in each.
- Part 8 can be checked by comparing trees: apart from this record, part 1's
  tests and their two bundles, nothing may differ from the work branch.
- Until 2c, the contract's writer on `main` depends on bundles made elsewhere.

## Validation

`rust/tests/contract_envelopes.rs` writes the envelopes of two committed bundles
and compares them with the SHA-256 digests IntelligenceOS pins as valid
fixtures. `rust/tests/refusals.rs` forges bundles and expects each to be
refused. A Chronos run is a **simulated result**, never an observation of a real
system; these checks say that a file is consistent, not that a model is right.

## Relationships

[ADR-0004](0004-incremental-scope.md) (small steps) and
[ADR-0005](0005-jdk-only-project.md) (the Java project's own rule).
