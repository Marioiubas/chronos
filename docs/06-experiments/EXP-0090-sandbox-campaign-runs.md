---
title: "EXP-0090 — Does the real Sandbox do what was predicted? (ADR-0070, S4)"
type: experiment
status: verified
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# EXP-0090 — Does the real Sandbox do what was predicted? (ADR-0070, S4)

## Question

[EXP-0089](EXP-0089-sandbox-predictions.md) has 132 predictions for 46 scenarios that nobody had tried. Does the real `brokerd` behave that way?

**Answer: yes, in all 1,320 runs.** No discrepancy, no missing run, no run that does not count.

- **At `169912a` no check failed but `b10`,** which is T5 as the owner decided it.
- **All three new predictions came true,** in ten of ten runs of each scenario. At `b5bd38c` an attempt could succeed after its *capability* was revoked, in two ways. At `4ede5de` the outputs of a revoked attempt were read on while the revocation's file was slow. **Both are gone at `169912a`.**
- **No new fault of Sandbox was found.** The campaign shows that the model describes these three commits well, in the situations that were tried.

**Corrected on 2026-12-26** after an [independent AI review](ai-review-sandbox-campaign-runs.md). It read the raw logs of all 1,320 runs itself and supports the result. It found one wrong number and several statements that were too strong. They are corrected here, and [EXP-0091](EXP-0091-sandbox-campaign-triage.md) says what else came of it.

**These are tests of the real program on one Linux host.** They are neither simulated results nor observations of a system in use, and they accept nothing.

## Setup

| Item | Value |
|---|---|
| Runs | GitHub, `ubuntu-24.04`, Sandbox workflow run [51958886783](https://github.com/Marioiubas/sandbox/actions/runs/51958886783) at `66a9616`, 2026-12-26 |
| Harness | Sandbox `447138d`, as in the campaign files |
| Programs | Built there from the three pins, with the digests of the campaign files. The workflow checked them before the first run |
| Predictions | Chronos `6eac2e4`, pushed before the runs and unchanged since |
| Comparison | Chronos `6eac2e4`, clean tree, Rust 1.97.0 |

```sh
chronos campaign rust/campaigns/sandbox-authority-169912a.json docs/06-experiments/data/exp-0090/observations/169912a OUT
cargo test --release --test sandbox_campaign        # in rust/: compares all 1,320 runs again
```

The campaign ran once, and no run was repeated, because the machine never stood still for the 200 ms that spoil a run. The longest was 130 ms. The script that sorted the runs into folders was written before any result was seen.

## Results

| Commit | Runs | With faults | Agree | A predicted failure seen | Discrepancies | Not observable |
|---|---|---|---|---|---|---|
| `b5bd38c` | 400 | 300 | 4,240 | 180 | **0** | 40 |
| `4ede5de` | 460 | 360 | 5,829 | 130 | **0** | 90 |
| `169912a` | 460 | 360 | 6,620 | 50 | **0** | 90 |

The last four columns count single results: outcomes, checks and measurements. Another 19,971 were not exercised, nearly all as predicted. **The ten scenarios without a fault are the group with no placed fault:** 300 runs, and no check failed in them.

| Failed as predicted | Scenarios, ten of ten runs each |
|---|---|
| `b5bd38c` | `b2` in 6, `b10` in 4, and `b3`, `b4`, `b7` and `b8` in 2 each |
| `4ede5de` | `b18` in 6, `b10` in 5, `b20` in 1, `b22` in 1 |
| `169912a` | `b10` in 5 |

## Is the result too good?

A comparison without any discrepancy may also mean that it does not look. Five things speak against that:

- **It objects when it should.** With one result falsified and one run removed, the same command reports one discrepancy and one missing run, and fails.
- **A second comparison agrees.** A separate script compared every raw result with its prediction, without Chronos's code. It used what the harness had concluded, so it could not find an error of the harness.
- **A second reading of the raw logs agrees.** That was the reviewer's, without the harness's code: the same outcome in every run, and the same failing checks in 1,300. In the other 20 it is a matter of definition (`b6`, in the review).
- **The runs are different runs.** All 1,320 files differ, and their times do too. Their results do not: ten repeats gave the same checks in every scenario but one. **So this is evidence of about 132 kinds, not of 1,320.**
- **Failures were there to be found.** 360 single checks failed, each where it was predicted.

**Many of the agreeing results could hardly have been otherwise.** Of 16,689, 7,840 are measurements such as the number of commands sent, and 1,270 are `b9`, which cannot fail here because no scenario changes the policy. And 102 of the 132 predictions say that nothing fails. The predictions for `4ede5de` and `169912a` could be exchanged in 39 of 46 scenarios without a discrepancy.

What explains the result is the choice of scenarios. The rule left out everything where two steps nearly coincide, and the models had been built from the code of these same commits and checked against trials of them.

## What was predicted and could not be seen

| Check | Where | Results |
|---|---|---|
| `b4`, a renewal reported as failed changed nothing | 4 scenarios at `b5bd38c`, 7 at each later commit | 180 not observable |
| `b3` and `b7`, about the same renewal | `leases-renewed`, at the two later commits | 40 not observable |
| `b4` again | Two scenarios in which no lease was there to change | 60 not exercised |
| `b1`, `b19`, `b20` | Seven cases at the later commits | 61 not exercised |

A failure would have shown in most of these. That the check *holds* there is not confirmed. The campaign files had named the first two rows before the runs.

## What agreed without being tested

| Check | Why the agreement says little |
|---|---|
| `b25`, no revocation waits for a file (`169912a`) | No revocation was asked for while another one's file was slow. [EXP-0091](EXP-0091-sandbox-campaign-triage.md) tests it |
| `b24`, over is not launched (`169912a`) | No attempt was over before its launch. Only the older trial T19 has such a case, for an MCP server |
| `b22` in `outputs-capability-revoked`, `b18` in `fences-revoked-then-newer-2`, and `b16` in both (later commits) | The daemon was killed about 1 ms after the revocation's row. What stopped then had no choice |
| `b8`, in `fences-older-after-newer` and `revocations-revoked-for-a-while` (later commits) | Not exercised. That the repair works is seen in the outcome: an error instead of a success |

**The three scenarios with a possible false alarm caused none.** In the 60 runs where it mattered, the refusal came before the kill each time, by 5 to 15 ms and mostly by 5 to 8. (This record first said 10 to 20 ms, from a file that rounds to 10 ms.)

## Limits

- **Agreement is no proof.** 46 scenarios, ten runs each, one kind of machine.
- **What the harness cannot do is still untested:** a clock that moves, lost answers, a daemon that stands still, approvals, two hosts, macOS. `b11` to `b13` and `b17` were never exercised.
- **Steps that nearly coincide are untested,** and that is where races live. 25 of the 52 classes of the search are of that kind or like it.
- **Sandbox's `main` has moved on** since `169912a`. This says nothing about it.
- **The Sandbox maintainer has not reviewed this.** The campaign files ask for that too. An AI agent that wrote neither side has.
- **The harness's own test does not run on `b5bd38c`,** only on the two later commits.

## Data

In [`data/exp-0090/`](data/exp-0090/artifacts.tsv): all 1,320 observations, what the harness printed, what was built, and the comparison. The full verdict tables are left out, because the command above makes them again; `not-committed.sha256` has their digests. Logs, signs of life and exit statuses of every run are in GitHub's artifacts until 2027-03-26, by the names and digests in `artifacts.tsv`.

## AI assistance

Claude ran the campaign, compared the results and wrote this record. The student should be able to explain why a campaign without a discrepancy is no proof, and how one shows that a comparison can fail at all.
