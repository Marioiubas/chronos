---
title: "ADR-0074 — Commit names of 64 digits in campaign and corpus files"
type: adr
status: accepted
created: 2026-12-28
updated: 2026-12-29
tags: [chronos]
---

# ADR-0074 — Commit names of 64 digits in campaign and corpus files

**Status: accepted 2026-12-28** by the owner, who was asked whether to propose it in IntelligenceOS. Built here; the format is proposed there as a draft pull request.

## Context

Git names a commit with 40 hex digits, or with 64 in a repository that uses SHA-256. NeuralSurgeon is such a repository. Campaign files (`chronos-campaign/1`) and corpus entries (`chronos-corpus/1`) take only 40, so [ADR-0073](0073-neuralsurgeon-run-record-campaign.md)'s N3 could not write its campaign file. Predictions and observations take either length since N1.

[ADR-0066](0066-shared-reliability-infrastructure.md) asks for a new version of a shared format to be proposed first when it cannot say something.

## Decision

- **`chronos-campaign/2` and `chronos-corpus/2`.** They are version 1, except that a commit's name has exactly 40 or exactly 64 lowercase hex digits. A cut or mistyped name is still refused.
- **Version 1 does not change.** Its files stay as they are, are still read, and still refuse 64 digits. Nothing is rewritten.
- **IntelligenceOS holds the campaign format,** as for version 1: `contracts/chronos/campaign/2`. The corpus format is Chronos's own.
- **A program run from its source has no built binary.** In its campaign, `binary_sha256` is the digest of the source files as the harness ran them, and `archive_sha256` that of the archive they came from. The harness says how it makes the first one.
- `accepts` stays `nothing` and `pins` stays `research`.

### Added 2026-12-29: a silent check

An AI review of N3 altered 590 observations so that every check had nothing to judge. `campaign` still said `agrees` ([review](../06-experiments/ai-review-neuralsurgeon-predictions.md), finding 5). A pass and a silence must not look alike.

**So version 2 differs from version 1 in a second way.** If the prediction always has one of these, and a run does not, the run leaves a gap of the new kind `silent`, and the campaign is `incomplete`:

- something for a check to judge: the run lacks the check, or calls it `not_exercised`;
- an outcome;
- a fault: `injected` is empty although the scenario has faults.

Such a run is still compared, so a discrepancy in it is still shown. As with an `extra` run, its gap is therefore not in the sum of compared runs and gaps. A harness that cannot see something says `not_observable`; that is no gap, and is listed as before. Version 1 keeps its rule, because its recorded results must stay the same. No campaign file of version 2 was in use yet, and the draft in IntelligenceOS says so too. The schema does not change.

## Alternatives

- **Let version 1 take 64 digits.** Its schema is published in a pull request and is pinned by digest. A file that calls itself version 1 and that version 1's schema refuses would be misleading.
- **Cut the name to 40 digits.** It would then name no commit.
- **New fields for programs without a binary.** Both digests already say what was run and where it came from.

## Consequences

- The readers take two versions. The difference is a flag for the check of a commit's name, and since 2026-12-29 the rule about silent checks.
- The first real file with 64 digits is NeuralSurgeon's campaign, written in N3. It is a fixture in the pull request.
- NeuralSurgeon's harness writes the two digests where `campaign` looks for them, since N3.

## Validation

`cargo test --release`: for both formats, version 2 takes 40 and 64 digits and refuses 39, 41, 63 and 65; version 1 refuses 64; version 3 is refused; all committed campaign files and corpus entries give the same results as before. In IntelligenceOS, a test shows that the two schemas differ in nothing else.

For the silent checks: 106 real runs of NeuralSurgeon at three commits ([EXP-0100](../06-experiments/EXP-0100-neuralsurgeon-harness.md)), read as a campaign of version 2 by the test `version_2_notices_what_has_gone_silent`, agree with no gap; a changed copy shows a gap for a silent check, a missing check, a missing outcome and an empty `injected`; and a discrepancy beside a gap is still counted.

## Relationships

Follows [ADR-0066](0066-shared-reliability-infrastructure.md) P5 and P6. Needed by [ADR-0073](0073-neuralsurgeon-run-record-campaign.md) N3.

## AI assistance

Written by Claude Code. The student should be able to explain why a wider field is a new version, although every old file would still be valid.
