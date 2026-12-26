---
title: "EXP-0089 — What should the real Sandbox do in scenarios nobody has tried? (ADR-0070, S3)"
type: experiment
status: verified
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# EXP-0089 — What should the real Sandbox do in scenarios nobody has tried? (ADR-0070, S3)

## Question

S2 showed that the harness repeats what was known. A test of the *model* needs scenarios that nobody has run, and predictions that nobody can change afterwards. Which scenarios are these, and what does the model say of each?

**Answer:** 46 scenarios with 132 predictions, committed before any of them ran on the real program.

- **At the newest commit, `169912a`, no check is predicted to fail except `b10`.** That is T5, as the owner decided it.
- **At the two older commits three predicted failures are new,** seen in the model only: at `b5bd38c`, success after the revocation of a *capability* (`b2`, in two scenarios), and at `4ede5de`, outputs that are read on after a revocation while its file is slow (`b22`). Both have the cause of a known trial. Every other predicted failure was seen before in another scenario.

**These are simulated results.** They say nothing about the real program until S4 runs them.

## Setup

| Item | Value |
|---|---|
| Models | `sandbox-authority-b5bd38c`, `-4ede5de`, `-169912a`, unchanged |
| Search | Chronos `8cec796`, clean tree, Rust 1.97.0 |
| Predictions | Chronos `fad0777`, clean tree, 1,000 seeds each, delays of up to 3 ticks a step |
| Harness for S4 | Sandbox `447138d894ac7cefb04ffd987266b8f16b5d7c1a` in the draft [pull request 34](https://github.com/Marioiubas/sandbox/pull/34) |
| Machine | Linux x86_64 container, 4 cores |

```sh
chronos explore docs/06-experiments/data/exp-0089/spaces/sandbox-fences.json OUT
cargo test --release --test sandbox_campaign        # in rust/
chronos predict rust/differential/sandbox-authority/NAME.json OUT runs=1000 model=sandbox-authority-169912a
```

## The search

Chronos can now place the harness's faults itself: a kill or a pause at a named step, a log or record files that cannot be written. Ten spaces were committed before their first run. Five have commands and up to two faults, five have commands only.

**48,497 runs, each under every model that covers it.** They fall into 52 classes by the checks that fail. At `169912a` there are only two kinds: nothing fails, or `b10`. A search is no proof.

## How the 46 were chosen

A rule chose them, and a test repeats it. In a drawn order it takes one run of each class, the rarest class first, and then more. A run fits only if:

| Condition | Why |
|---|---|
| Every fault strikes and keeps the harness's distances | Otherwise the harness refuses the run |
| Its result is the same for 1,000 seeds, with steps up to ten times as fast, and with every event 4 ticks earlier or later | The model's steps take time and the real ones next to none |
| The harness can make it and see it | See the review below |

Two are from EXP-0079, whose author predicted them and nobody tried them: a capability's revocation that cannot be stored, and an attempt that ends between the row and the file of its revocation. The second had two ticks between its steps, so its times are set again.

| Group | Scenarios |
|---|---|
| Revocations | 7 |
| Leases | 7 |
| Fences | 7 |
| Outputs | 7 |
| MCP servers, not at `b5bd38c` | 6 |
| **No placed fault** | 10 |
| From EXP-0079 | 2 |

**25 of the 52 classes have no run that fits,** and [`classes.csv`](data/exp-0089/classes.csv) names them. In most, two steps nearly coincide. They stay untested on the real program.

## What is predicted

| Commit | Predictions | No check fails | Checks predicted to fail (scenarios) |
|---|---|---|---|
| `b5bd38c` | 40 | 27 | `b2` (6), `b10` (4), `b3` (2), `b4` (2), `b7` (2), `b8` (2) |
| `4ede5de` | 46 | 34 | `b18` (6), `b10` (5), `b20` (1), `b22` (1) |
| `169912a` | 46 | 41 | `b10` (5) |

Each scenario's description says that it was not tried, which checks should fail at each commit, and in which trial such a failure was seen before. [`predictions.csv`](data/exp-0089/predictions.csv) has all of it in one table.

## The review, and a first set that was withdrawn

The first 46 were committed and pushed at `9205c2e`. Then an AI agent that wrote none of this reviewed them ([both reports and the answers](ai-review-sandbox-predictions.md)). **Eight could not have given a fair result:**

- three needed a kill after a step that had been refused, where the harness never strikes;
- four revoked a capability that nobody had been given, which the real program refuses and the model does not;
- one sent a command at the very tick of a kill.

One more promised what no run can show, and `b22` was called known. **No scenario had run, so the set was withdrawn and chosen again** with a rule for each of these. The nine are kept in [`withdrawn/`](data/exp-0089/withdrawn/leases-renewed-twice.json), and a test shows that the rule refuses them.

**The second look found no scenario to withdraw.** It found a wrong limitation in the campaign files, `b2` for a capability called known, and a gap in the new rule that no chosen scenario falls into. All three are corrected. The scenarios' commands, times and faults stayed the same, and so did every prediction.

**A set before that one** was never used: with fewer seeds in the rule, 8 of its 132 predictions left two results open.

## The campaign files

One for each commit, in [`rust/campaigns/`](../../rust/campaigns/sandbox-authority-169912a.json): `sandbox-authority-b5bd38c`, `-4ede5de` and `-169912a`. They accept nothing and pin for research only. Each names the scenarios and predictions by digest, the harness, the digest of the daemon, and ten runs for each scenario: 1,320 in all.

- **The daemon is the one that GitHub builds.** Two GitHub runs, at `be1aecf` and `b6199eb`, built the same bytes. A local build differs, so its runs are refused.
- **The harness got one line for this** (`447138d`): `chronos campaign` reads the daemon's digest under a name that the harness did not write. It was left over from S2. One run of a known scenario went through the whole path.

## Limits

- **What the harness cannot do is not tested:** a daemon that stands still, a clock that is changed, a lost answer, approvals, two hosts, macOS. So `b9` can only hold, `b11` to `b13` are not exercised, and six predictions of EXP-0079 stay untried.
- **ADR-0070 hoped for a moving clock and lost replies as new ground.** They are not here. Capabilities, fences and starts under faults are.
- **The model takes any name for a capability.** The real program refuses one it never issued. The scenarios avoid it, and the models stay as recorded.
- **A renewal without a row can be hard to see.** It shows only in how long the attempt lives and how it ends. Where a kill hides that, or the attempt has no lease or is over, `b3`, `b4` and `b7` can be not observable. In `leases-renewed` at the two later commits a failure would show, but a success cannot be confirmed.
- **Three scenarios kill the daemon right after a failed revocation:** `revocations-workload-revoked`, `leases-revoked-then-renewed-2` and `servers-revoked-2`. If the kill came before the answer, the comparison would show a false discrepancy. Earlier runs had 7 to 17 ms between the two. It is said here so that nobody has to explain it afterwards.
- **The newest commit here is not Sandbox's newest.** Pull request 36 has since changed how running sessions are told of a revocation. That version needs a model of its own.
- **The author of the model wrote the rule too.** The review was made by an AI agent, and no person has reviewed this.

## AI assistance

Claude wrote the generator, the spaces, the rule, the predictions and this record. The student should be able to explain why predictions are committed first, why a result must not depend on how fast steps are, and why withdrawing a set before any run is fair and after a run is not.
