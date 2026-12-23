---
title: "EXP-0073 — Does a campaign file reproduce EXP-0069, and notice one missing run? (ADR-0066 P6)"
type: experiment
status: verified
created: 2026-12-23
updated: 2026-12-23
tags: [chronos]
---

# EXP-0073 — Does a campaign file reproduce EXP-0069, and notice one missing run? (ADR-0066 P6)

## Question

If the campaign of [EXP-0069](EXP-0069-computemesh-1.3.0-campaign.md) is written down as one file, does one command give
the same verdicts for all 460 runs? Does it notice when one run is missing?

**Answer: yes to both.** Each host has its 8,350 verdicts, row for row. With one observation removed the campaign is
`incomplete`.

## Kind of result

A **comparison of simulated results with implementation tests**, both made earlier. Nothing here ran ComputeMesh, so this
adds no evidence about it. It is a test of the new command.

## Method

| Item | Value |
|---|---|
| Code | `2a41a7d`, clean tree, Rust 1.97.0, Linux x86_64 |
| Campaign | [`rust/campaigns/computemesh-1.3.0-services.json`](../../rust/campaigns/computemesh-1.3.0-services.json), written on 2026-12-23, **after** the runs. It says so |
| Predictions | EXP-0068's 23, committed before the runs |
| Observations | EXP-0069's 460: 23 scenarios, ten runs each, on Linux and macOS |

```sh
chronos campaign rust/campaigns/computemesh-1.3.0-services.json docs/06-experiments/data/exp-0069 build/p6/full
```

For the second question I ran it on a copy without `macos/observations/service-stop/run-7.json`.

## Results

| Campaign | Status | Exit | Runs compared | Verdicts per host |
|---|---|---|---|---|
| All observations | `agrees` | 0 | 460 of 460 | 8,350: 4,090 agree, 30 reproduced, 3,380 not observable, 850 not exercised |
| One removed | `incomplete` | 1 | 459 of 460 | the missing file is named |

- **The rows are EXP-0069's.** A test compares all 16,700 with the committed tables, without regard to order.
- **`agrees` includes 60 predicted failures that were observed**, among them C1-1 in all 20 of its runs. The command
  lists them, because agreeing with a prediction does not make the behaviour right.
- **Running it twice gives the same bytes.**

Tests change a small campaign in one way at a time:

| Changed | Result |
|---|---|
| A run or a whole platform is missing | `incomplete` |
| A run nobody stated, in a platform's directory or anywhere beside it | `incomplete` |
| The harness calls the run inconclusive, or it holds no result | `incomplete` |
| Another binary, archive, revision, harness, scenario or evidence class; a copy; two runs with one name | `incomplete` |
| A run differs from its prediction | `differs` |
| A run differs and another is missing | `incomplete` |
| The file accepts something, names other pins than research pins, claims a review, or leaves a field out | refused, exit 2 |

## Data

In [`data/exp-0073/`](data/exp-0073/): both reports and both outputs. The two tables of verdicts (2.7 MB each) and the
manifests are not committed. [`not-committed.sha256`](data/exp-0073/not-committed.sha256) has their digests.

## Limits

- **The file fixed nothing in advance.** No campaign has yet been written before its runs. That is what the format is for.
- **"Before any run" is a statement.** The command cannot check when a file was written. The commit history can.
- **The binary's digest is the harness's word.** Chronos never sees the binary.
- **Older harnesses do not fit.** The observations of the rc.3 campaign do not name their binary, so they would be refused.
- The code, the file and this record have one author. An independent review is outstanding.

## AI assistance

Claude wrote the command, the tests, the campaign file and this record. The student should be able to explain why
`incomplete` comes before `differs`, and why neither `agrees` nor any other status accepts a release.
