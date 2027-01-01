---
title: "EXP-0114 — Does a model of IntelligenceOS's decisions give what the trials showed? (ADR-0076, W1)"
type: experiment
status: verified
created: 2027-01-01
updated: 2027-01-01
tags: [chronos]
---

# EXP-0114 — Does a model of IntelligenceOS's decisions give what the trials showed? (ADR-0076, W1)

## Question

[ADR-0076](../05-decisions/0076-intelligenceos-control-campaign.md) asks for a model of how IntelligenceOS decides from its ledger: what may be deployed, what a rollback goes back to, whether a gate passes, and which model answers a request. It must give T1 to T10 as they were seen on the real program, break no check without a fault, and need no rule that is not in the source. Does it?

**Answer: yes.**

- **Before the repair (`209ae9f`), the model shows T1 to T10. After it (`f9a021b`), none of them.**
- **It gives the same answers as the real programs.** In 2,438 comparisons every answer was the same, and in 2,008 of them every exit code too.
- **Without a fault no check fails,** at either commit.

**The model showed one small gap that is left at `f9a021b`,** and the real program has it too: [evidence that changes without a new record](#the-gap-that-is-left).

## Kinds of result

| Kind | What it is here |
|---|---|
| Simulated results | Everything about the model |
| Implementation tests | The comparison, which ran the real `intelos` of both commits on one Linux machine, with a stand-in for the model server |

Neither is campaign evidence or an observation of production, and neither may count as operational evidence in IntelligenceOS.

## Versions

| Item | Value |
|---|---|
| `intelos-control-209ae9f` | `209ae9fa5ff3c442b82ed1c0ed72d6d4bc505f85d23f33e1a994f5f63a733af0`, before the repair |
| `intelos-control-f9a021b` | `f9a021bb3a5efcef585e1a9a177a56fe3512d435c8e86ddb14c83637aa9f9498`, the merged repair ([EXP-0113](EXP-0113-intelligenceos-repair-on-linux.md)). The program in the comparison was built from `297a85b`, whose files are the same |
| Those are | Research pins: they accept nothing |
| Chronos | `8e095e31d4289769f01f53ea16ee499e74fef81e`, clean tree, for the scenarios |
| Machine | Linux x86_64 container, 4 cores, Rust 1.97.0 |

## What the model is

- **A step is one read of the ledger, one look at the files, one append, or one answer.** The order of the steps of several programs is what can go wrong.
- **One machine:** one ledger, the programs that people start, one control API, and one gateway with its remembered evidence.
- **Commands:** approve a policy, evaluate, train, read a CodeProof report, take in an envelope, deploy, roll back, promote, ask a gate, start the gateway, and send it a request. Three more change a file: the policy, the data set, or the commit that a project is at.
- **Faults:** a kill or a pause before a named step of a command, a ledger that cannot be read or cannot be written for a while, and a clock that is set.
- **Results are given.** The model does not measure anything. It is told that an evaluation passes, and it knows for which weights, data and part of the data.
- **A tick is no length of time.** The gateway's five seconds are 50 ticks, and the five minutes of the clock rule are 3,000.

## What is checked

`w1` to `w11` are those of the ADR. It says that a check has one rule, and that a repair which changes what is promised gets a new check. So there are seven more:

| | Check | Promised at `209ae9f` | At `f9a021b` |
|---|---|---|---|
| `w12` | A gateway that cannot read its ledger sends nothing on evidence of more than three refreshes | No | Yes (T2) |
| `w13` | A request that the gateway refuses by policy has a record | Yes, as `w5` of the ADR says | No: its threat model excepts a ledger that cannot be written |
| `w14` | A request that went to a model has a record, also if the gateway dies | Yes | Yes (T3) |
| `w15` | Nothing rests on an evaluation of a part of the data | Yes, for a promotion | Yes (T8) |
| `w16` | A promotion compares with an evaluation of the weights in use | No | Yes (T9) |
| `w17` | A rollback that names a deployment undoes that one | No: it cannot name one | Yes (T6) |
| `w18` | A rollback that names none undoes what its operator saw | No | No: documented, two such rollbacks undo each other |

`w7` and `w8` are questions at `209ae9f` and promises at `f9a021b`.

## Results

### The scenarios

29 files, each with 20 seeds. The seed changed no outcome. [`results.csv`](data/exp-0114/results.csv) has all of them, and [`runs/`](data/exp-0114/runs/) one run of each with its trace.

| Scenario | Fails at `209ae9f` | Fails at `f9a021b` |
|---|---|---|
| T1: a rollback after a failed training; a rollback to a training whose warnings were waived | `w2` | None |
| T2: the ledger cannot be read | `w5` `w12` `w14` | None |
| T3: the ledger cannot be written | `w5` `w13` `w14` | `w13` |
| T3: the ledger fails while a model answers; the gateway is killed then | `w5` `w14`; `w14` | None |
| T4: a report fails later; a report comes back | `w7` | None |
| T5: an evaluation fails during a deployment; the same with three programs; a policy changes during one | `w1`; `w1`; `w3` | None |
| T6: two deployments at once; a rollback is overtaken | `w8` | None |
| T6: two people undo the same deployment, and say which | `w17` | None |
| The same, and they do not say which | `w18` | `w18` |
| T7: the clock was ahead | `w1` `w6` | None |
| T8: an evaluation of a part | `w15` | None |
| T9: a promotion compares with other weights | `w16` | None |
| T10: a commit or a binding that cannot be read | `w6` | None |
| **The data change during a deployment** | `w1` | **`w1`** |
| Eight others: no fault, what must be refused, evidence that keeps changing, killed deployments, a policy or an evaluation that changes while the gateway serves, a simulation alone, old evidence | None | None |

### The same answers as the real programs

A script ran the same commands with the real `intelos` of each commit. It holds a program in the middle of its reading, kills it, makes the ledger fail, or shifts the clock, all from outside. Compared is what each command answered and which model each name serves at the end, and for the second script also the exit status or the HTTP status.

| Cases | Comparisons, both commits | Different |
|---|---|---|
| The 29 scenarios | 58 | 0 |
| First script: random commands, and every hold and kill in chosen cases, 186 cases | 372 | 0 |
| Second script, with the status: 15 chosen cases | 30 | 0 |
| The same, 500 random cases without a hold | 1,000 | 0 |
| The same, 359 random cases with programs held or killed in the middle | 718 | 0 |
| The same, 130 random cases with a held program and a clock that jumps | 260 | 0 |

- **141 more random cases are left out,** because the script did not manage to hold the program where the case says. Their answers say nothing about the model.
- **In three places the words may differ, and the comparison does not count it.** `auto` takes one of two equal models by price, and the model has no prices. Where the first script kills a program while it reads, the model has sometimes refused already; neither leaves a record. And a promotion that is refused for an evaluation does not always say of which model.
- **The first script found an error in the model,** which is corrected: two reports with the same name about different commits were one record.
- **The second script is the one that the reviewing agent wrote,** extended here. At first 4 of its 2,026 comparisons differed. They were errors of the script: it let a held program go on at another moment than the case says, or an age fell within a few ticks of its limit, where the model's commands take time and the script's take none.
- **Kept as a test:** [`real-answers-scenarios.jsonl`](data/exp-0114/real-answers-scenarios.jsonl), [`real-answers-cases.jsonl`](data/exp-0114/real-answers-cases.jsonl) and 300 of the cases with a status, [`real-answers-with-codes.jsonl`](data/exp-0114/real-answers-with-codes.jsonl). `cargo test` compares the model with them.

### Random runs of the model

10,000 random runs for each commit, with up to 14 more commands and three faults, and a kill and two pauses before every step of every command in four scenarios. At `f9a021b` only `w1`, `w13` and `w18` ever fail, and `w1` only for the gap below.

## The gap that is left

A deployment looks at the evidence first and records later. Since the repair it starts again if a newer **record** arrived in between. But what makes evidence outdated is not always a record:

- the data set changes,
- the evaluation reaches its greatest age, or the clock is set.

If one of these happens in that short moment, a deployment is recorded although its evaluation no longer counts. The gateway sees it at its next look and answers nothing with that model for the task.

- **In the real program too, at both commits:** with the data set changed while `deploy` was held in that place, the deployment was recorded. A second one right after it was refused. The same happens when the evaluation reaches its greatest age there.
- **Small.** The moment is short, and the gateway catches it within one refresh.
- **Kind** (ADR-0052 §7): 3, a rule that is not stated exactly. "At that moment" is the ADR's reading, and IntelligenceOS's documents speak of newer records. Its maintainer decides: one sentence, or a second look at the files before the record.

## Tests

- **Every check has a case in which it must speak,** and a second look at the same case, without the fault, in which it must not.
- **Damaged copies.** 133 errors were put into a copy of the model, its checks, its reader and its minimiser, one at a time. A test notices 129. The other 4 change nothing that can be seen: a second try reads no new policy, and the name of a report already tells its result. [`damages.csv`](data/exp-0114/damages.csv) has them all.
- **Chronos's own checks** ran in this container before the commit: `cargo test --release` 1,141 passed, 0 failed, 6 ignored as before; clippy and the format clean; `corpus-check` 25 of 25; `java tools/Chronos.java verify` passed.

## The AI review

A separate AI agent that wrote neither side read the model and both versions of the source, and ran the real programs with a script of its own ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). **Its first verdict was that W1 was not met:** one rule of the model was not in the source, and evidence from Chronos could pass as real evidence in the model. Both are corrected, with most of its other findings. [The findings and the answers](ai-review-intelligenceos-model.md) are a page of their own.

## Limits

- **One reading of the source.** The model and its checks were written by the same agent. What it read wrong is wrong in both. The comparison with the real programs is what can show that.
- **The checks look for a wrong yes.** A program that refuses everything would pass all but one of them. Only `w9` also asks whether a gate fails for a simulation alone.
- **`w12` has nothing to look at in `f9a021b`:** a ledger that cannot be read cannot be written either, and then nothing is sent for that reason. It reports `not_exercised`.
- **Left out:** prices, streaming, data classes, signed policies, a waiting lock, loss of power, and the second record that `train` can write for NeuralSurgeon. The report of each run lists them.
- **The comparison ran on one Linux machine** with a stand-in model server. macOS, Windows and real language models were not tried.
- **Nothing here says how often** a fault happens, or how long anything takes.

## Repeat it

```sh
cd rust && cargo build --release && cargo test --release --lib intelos && cd ..
rust/target/release/chronos scenario rust/scenarios/intelos/data-during-a-deploy.json build/w1
rust/target/release/chronos predict rust/scenarios/intelos/data-during-a-deploy.json build/w1 runs=20 model=intelos-control-f9a021b
```

The scripts that ran the real programs are not committed. A harness that anyone can run is W2.

## AI assistance

Claude Code wrote the model, its checks, the first script and this page. Another AI agent reviewed them and wrote the second script. The owner decided to build it.
