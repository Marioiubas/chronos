---
title: "ADR-0062 — A model of ComputeMesh 1.3.0-rc.9 (restarts counted when due)"
type: adr
status: verified
created: 2026-12-22
updated: 2026-12-22
tags: [chronos]
---

# ADR-0062 — A model of ComputeMesh 1.3.0-rc.9 (restarts counted when due)

**Status: accepted** as part of ADR-0059, which the owner accepted on 2026-12-21
and which is on the branch `claude/blissful-gates-63nq3i`. On 2026-12-22 the owner
chose where the work goes: a new branch, `claude/computemesh-1.3.0-rc.9-campaign`,
from this line's head `0192178`. The other branch keeps its own model as the rc.3
record. One later ADR would unify the two.

**Integrated** on 2026-12-22 into `claude/blissful-gates-63nq3i`, with one model for all
versions ([ADR-0063](0063-one-computemesh-services-model.md)). ADR-0060 and ADR-0061 are the
other line's former 0054 and 0055.

**Numbering, as written before the integration.** 0058 to 0061 are not free: 0058 and 0059 are used on the other
branch, and 0060 and 0061 are reserved there for this line's 0054 and 0055 when the
lines are integrated.

## Context

- rc.9 (`e4a7c96a4b9391d2a5e4ded294b9ef702e910cd9`, frozen as
  `candidate/1.3.0-rc.9`) runs rc.7's code. `git diff aceac04 e4a7c96 -- src`
  changes no line that is not a comment.
- Its documentation (`docs/failure-semantics.md`, "The bound") is new. A restart is
  counted when it becomes **due**, not when it starts. So a replica that waits to
  start again is one ahead of its real restarts, and stays so if the service is
  stopped in that gap. Per replica, with *k* dispatches lost before their start:
  - `starts − 1 ≤ restarts ≤ starts − 1 + k` while its latest start runs, or if the
    service was stopped while it ran;
  - `starts − 1 ≤ restarts ≤ starts + k` while a restart is due but not started, or
    if the service was stopped in that gap;
  - a service's `restarts` is the sum over its replicas, so the allowances add up.
- `s3b-restart-bound` (ADR-0061) cannot test this. It judges a service only when
  every replica runs, so it never looked at a waiting or a stopped one.

## Decision

### 1. The pin

`V1_3_0_RC9` is `computemesh-1.3.0-rc.9`, source
`computemesh@e4a7c96a4b9391d2a5e4ded294b9ef702e910cd9 (1.3.0-rc.9)`: the seventh
pin. Its rules are rc.7's, through the same code path. rc.8 gets no pin, since its
code is also rc.7's and its wording was replaced.

### 2. The check: `s3c-restart-bound`

`RestartContract::DueBound` applies the bound above to each replica and compares the
service's `restarts` with the sums. It is judged whenever the coordinator is up at
the end, whatever the replicas are doing. Every input comes from the trace, never
from the coordinator's counters:

| Input | Read from |
|---|---|
| starts | the workers' `TaskStarted` |
| a restart is due | the latest start was followed by an accepted exit, by the loss of its worker, or by a coordinator restart that restored the service. A stop is none of these |
| k | an `AssignSent` whose worker was lost, or whose coordinator crashed, and that no worker started or answered |

`s3b-restart-bound` is unchanged and still judges rc.5 to rc.7. rc.9 is not judged
by it: a property that skips the new states would look like evidence about them.

### 3. Scenarios: `rust/differential/rc9/`

These are rc.7's 16 files with only the model changed (a test keeps it so), plus:

| Scenario | What happens | starts | `restarts` | Bound |
|---|---|---|---|---|
| `service-stop-during-backoff` | one replica exits 3 times, and the service is stopped 1 s into the 4 s backoff | 3 | 3 | 2..3 |
| `service-two-replicas-backoff` | the same with two replicas, both waiting | 6 | 6 | 4..6 |
| `service-stop-while-running` | the control: 2 exits, stopped while the third start runs | 3 | 2 | 2..2 |

No new scenario key was needed: `cancel` already stops a service.

### 4. Predictions (20 seeds each)

- The three scenarios predict the table above in 20 of 20 runs, with
  `s3c-restart-bound` holding.
- The seven batch scenarios predict as under 1.2.1, and the nine carried service
  scenarios predict rc.7's starts, restarts and k, now judged by `s3c`.

### 5. The check is not vacuous

Tests put each earlier defect back under rc.9's contract, and `s3c` fails each time:

- CM13-04, a start not counted: 2 starts, `restarts` 0.
- CM13-05, a dispatch never sent but counted: 1 start, `restarts` 1, k 0.
- CM13-06, failed starts counted: 1 start, `restarts` 4, k 0. It also fails while the
  replica is still failing, so the looser level does not hide it.

### 6. Earlier pins unchanged

All 64 scenario files that existed before (1.2.1 and rc.4 to rc.7) predict byte for
byte the same with this build as with a build of `0192178`.

### 7. Compared with real runs

[EXP-0063](../06-experiments/EXP-0063-computemesh-1.3.0-rc.9-campaign.md): ten
runs of each scenario on Linux and ten on macOS, against the frozen rc.9 package. `s3c-restart-bound` passed
in all 240 service runs, and the three scenarios of §3 gave the predicted starts and
`restarts` every time. The only discrepancies are the known kind 2 harness error of
`cancel-then-worker-kill`, on both hosts. Windows was not run.

## Alternatives considered

- **Widen `s3b` instead.** Rejected: rc.5 to rc.7 are judged by the bound their own
  documentation gives, and their recorded verdicts must stay as they are.
- **One loose bound, `≤ starts + k`, everywhere.** Rejected: it would excuse CM13-05,
  where one start shows `restarts` 1 while the replica runs.
- **Judge the state from `restarts` itself.** Rejected: the check would then agree
  with whatever the coordinator reports.

## Consequences

- An rc.9 prediction refuses observations of rc.7, and the reverse, although the code
  is the same. Evidence stays tied to the candidate that produced it.
- One documented state has no scenario of its own: a replica waiting because no
  worker is free. `s3c` would judge it, but no real run places it yet.
- The model is a simulation. A holding prediction is not evidence about ComputeMesh;
  that comes only from the real runs compared with it.

## Verification

The commands and results are in the
[journal entry](../07-journal/2026-12-22-computemesh-1.3.0-rc.9-model.md).
