---
title: "EXP-0074 — Does a model of CodeProof's log give what the trials showed? (ADR-0069 L1)"
type: experiment
status: verified
created: 2026-12-23
updated: 2026-12-23
tags: [chronos]
---

# EXP-0074 — Does a model of CodeProof's log give what the trials showed? (ADR-0069 L1)

## Question

A model of CodeProof's transparency log was written from its source. Does it give the results of trials T1 to T5
([ADR-0069](../05-decisions/0069-codeproof-log-campaign.md)) without a rule that is not in that source? Does it stay silent
in the three controls?

**Answer: yes to both.** It also predicts three failures that nobody has tried on the real program.

## Kind of result

**Simulated results** about a model. The trials they are compared with were made by hand and are not campaign evidence. The
model was written by someone who knew the trials' results, so agreement shows that the rules suffice, not that they are right.

## Method

| Item | Value |
|---|---|
| Code | `5c917f5`, clean tree, Rust 1.97.0, Linux x86_64 |
| Model | `codeproof-log-1.0.0-rc.5`, read from CodeProof `17f32201b9972f4e4c2ec7331f5786f0f3831b12` |
| Scenarios | 16 files in [`rust/scenarios/codeproof/`](../../rust/scenarios/codeproof/), one run each, seed 1 |

One to three writers share a log file and a lock file. One tick is one operation on a file. A fault names the step it
strikes: a kill, a pause, or a change of one writer's clock. Every report counts the faults that did not strike; here there were none.

```sh
cd rust && target/release/chronos scenario scenarios/codeproof/t4-two-takeovers.json build/log
```

## Results

The outcome lists each command's exit status in order, then the log's state and its sequence numbers. The full table is
[`results.csv`](data/exp-0074/results.csv).

| Scenario | Outcome | Failed checks | Trial |
|---|---|---|---|
| T1, clock 60 s back | `1:0 2:0 3:1 4:2 5:1`, INVALID `0,1` | `l3` | same |
| T2, killed before the newline | `1:0 2:killed 3:0 4:0 5:2 6:2`, unreadable | `l1` `l3` `l4` | same |
| T3, half an entry | `1:0 2:killed 3:2 4:2`, unreadable | `l4` | same |
| T4, two takeovers, one paused | `1:0 2:killed 3:0 4:0 5:1`, INVALID `0,1,1` | `l2` `l3` | same |
| T5, empty lock; unreadable lock | `1:0 2:killed 3:2 4:0`, valid | `l4` | same |
| A gate after T1; a gate that cannot lock | the gate exits 2 | `l3`; `l4` | same |
| Three controls | every command exits 0, valid | none | same |
| A revocation while an append waits for the lock | the append exits 2 | none | not tried |
| One gate with an older layer | the gate exits 2 | none | not tried |
| **A gate after T2's kill** | the gate exits 0, its decision cannot be read | `l1` `l3` **`l6`** | not tried |
| **A revocation during a double takeover** | the revoked key is used after its revocation | `l2` `l3` **`l5`** | not tried |
| **Two gates at once, two layer serials** | the older layer is logged after the newer one | **`l7b`** | not tried |

- **The three in bold are predictions, not findings.** The first matters most. ADR-0069 says that no gate was opened in the trials. The model says that
  a gate can let a change through while its decision is lost. The change would still have met the gate's policy.
- **A kill does harm at three steps only:** before the lock has its text, halfway through the entry, and before
  the newline. A test kills a gate at every step it takes.
- **In the model only a dead lock lets two writers meet.** With two writers paused before every pair of steps, all runs without a dead lock keep
  every check. With one, each run that breaks a check breaks `l2`.
- **Smallest failures:** T2 needs two commands and one kill. T4 needs three commands, one kill and a pause of one tick.

## Checks of the checks

Each of the 10 places where a check reports a violation has a hand-written trace that makes it report. A test counts them. The
checker reads the log's state from the trace by itself, and agrees with the model's `verify-log` in 450 paused runs.

## Data

In [`data/exp-0074/`](data/exp-0074/): every trace, report and manifest, and three minimized scenarios. All 19 manifests pass
`verify-evidence` for a clean, known build.

## Limits

- **Nothing here ran CodeProof.** On the same day T1, T2 and T4 were repeated by hand on its binary, twice each, with the same exit statuses. Those are again trials.
- **A tick is not a duration.** The model cannot say how often two takeovers meet.
- **A step is assumed whole.** Only the lock's text and the entry can be cut short, and always in the middle.
- **Not modelled:** hashes that fail, power loss, a pid used again, several hosts, and whatever a gate decides without the log.
- **Check `l3` was corrected afterwards** ([EXP-0075](EXP-0075-codeproof-log-predictions.md)). No verdict here changes.
- The model, the checks and this record have one author. An independent review is outstanding.

## AI assistance

Claude wrote the model, the tests, the scenarios and this record. The student should be able to explain why a missing newline does no harm
until the next append, and why the checker must not reuse the model's own log.
