---
title: "EXP-0120 — A model of CodeProof's log after its repair"
type: experiment
status: verified
created: 2027-01-01
updated: 2027-01-01
tags: [chronos, experiment]
---

# EXP-0120 — A model of CodeProof's log after its repair

**In short:** the model reads CodeProof 1.0.0-rc.14 from its source. In 82 scenarios it breaks none of the promises that the documents make. Half an entry of a killed writer still stops everybody, and the
documents say so. These are simulated results. The predictions are committed before the real program runs any of the scenarios in a campaign.

## Question

[ADR-0077](../05-decisions/0077-codeproof-log-repaired.md): do the four causes of [EXP-0078](EXP-0078-codeproof-log-triage.md) go away at commit `8cf309c6cac0bf36a20a95d7cdd84220ee82aae3`, and does the
new lock have faults of its own?

## The model

`codeproof-log-1.0.0-rc.14`, in `rust/src/codeproof/repaired/`. It shares the words of a scenario file with the older model and nothing else that decides a result. It has 21 steps, kills and pauses at each of
them, an error of the disk at six, and a clock for each writer. Eleven checks read the trace alone.

Its source was read at the pin. Six things were also tried by hand on a build of that commit (SHA-256 `f4e34cfda6fedd387947facebda82ac1ffe9cbe2ea0f4229c972e3ef5f989479`), on Linux, on 2027-01-01:

| Tried | Seen |
|---|---|
| `verify-log` on a missing log, and on an empty one | Exit 2; exit 0 and `VALID: 0 entries` |
| Half an entry at the end | `verify-log` waits one second and exits 2. An append exits 2 |
| A last entry without its newline | It verifies. The next append exits 0, and the log has one line more, not a joined one |
| An entry twice | `INVALID`, exit 1. An append refuses |
| An empty lock file, waiting 1 s and 8 s | Exit 2 after one second; exit 0 after 5.0 s |
| A lock file with `43`, or with a dead process's number and half a host name | Refused, also after 8 s. The message says to remove the file by hand |

**The last row is outside the model.** A kill cannot leave such a file, because the name is one write and a kill of the model falls before, halfway or after it, where half is past this machine's short host name. A full disk
or a hand can. The documents promise five seconds for a lock "that does not name its writer", so the words and the program differ in this corner. It goes into the report to CodeProof as a remark.

## The scenarios

82 files in `rust/differential/codeproof-1.0.0-rc.14/`:

- **31 from the old campaign,** with only the model's name and the description changed. Two of its 33 cannot happen any more: a pause between an entry and its newline (`takeovers-on-one-line`), and a pause
  in a write that is now refused first (`revoked-two-takeovers`).
- **51 new ones,** aimed at the new code: one dead lock and two or three writers, stopped at each step of taking it over; a living writer whose file does not name it yet, or is not locked yet; a file that
  names nobody, with a short and a long wait; clocks a little and far behind; two gates at once; and a disk that reports an error.

Six had been seen on the real program by hand, and their descriptions say so. The other 76 are marked `Not tried`.

## Results

1,000 seeds each, 82,000 simulated runs:

- **No invariant is broken in any run.** Revoked keys (`l5`) are reached by three scenarios and policy serials (`l7`, `l7b`) by 11. Every other invariant is reached by at least 27.
- **`l11`, the hypothesis, fails in three:** `half-entry`, `half-entry-gate` and `half-first-entry`. The documents say that such a log must be repaired by hand.
- **80 scenarios have one outcome in all seeds.** The other two are gates that start together without any pause, so which one comes first is open.

The tests go further than the scenarios. They kill a writer at every step, kill a second one while it takes the lock over, and pause two writers before every pair of steps, with no lock in the way, a dead
writer's, and one that names nobody: 1,083 schedules. None breaks a promise.

## Checks of the checks

Each of the 13 places that report a violation is shown to report one, on a trace written by hand and changed. Three more traces are at the edge of what is allowed, and pass. The checker reads the log on its
own. In the 1,083 schedules its reading agrees with the model's each time.

**The older model did not move.** Its 33 committed predictions come out byte for byte, and its tests pass unchanged, although both models now share one reader of scenario files.

## Reproduce

```sh
cd rust && cargo test --release codeproof && cd ..
rust/target/release/chronos predict rust/differential/codeproof-1.0.0-rc.14/claims-crossed.json OUT runs=1000
```

The predictions are in [data/exp-0120](data/exp-0120/predictions/claims-crossed-prediction.json).

## Limits

- A model of the source, by the same session that wrote the older one. Only the campaign can say whether the real program does the same.
- Nothing about interrupts, several names for one log, other hosts, a power cut, Windows or macOS.
- A half write is half of the bytes. Other lengths are not tried.
