---
title: "ADR-0052 — Real-system differential verification against ComputeMesh (D1–D5)"
type: adr
status: accepted
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# ADR-0052 — Real-system differential verification against ComputeMesh (D1–D5)

**Status: accepted** by the owner on 2026-12-20 ("Accept and start D1"). D1 is
built; see [D1 as built](#d1-as-built-2026-12-20). The owner answered Q1 on
2026-12-20 ("Draft PR in ComputeMesh"), and D2 is built; see
[D2 as built](#d2-as-built-2026-12-20). D1–D5 are done, and the owner has answered all five questions (Q4 and Q5 in
[the owner's answers to Q4 and Q5](#the-owners-answers-to-q4-and-q5-2026-12-20)); see
[D3 as run](#d3-as-run-2026-12-20), [D4 as run](#d4-as-run-2026-12-20) and [D5 as run](#d5-as-run-2026-12-20). Accepting this ADR
does not authorize any merge, any push to ComputeMesh beyond the draft pull
request's branch, or any change to CodeProof acceptance pins.

## Context

[ADR-0047](0047-computemesh-model.md) built a model of ComputeMesh 1.2.1 (read
from `Marioiubas/computemesh` at `4108eea`, tag `v1.2.1`). Its seeded runs
([EXP-0044](../06-experiments/EXP-0044-computemesh-model.md)) are **simulated
results about a model**. They say what the model does. They do not say what
ComputeMesh does. EXP-0044 left predictions that only the real code can settle:

- **Worker process crash.** H4 ("no orphans") failed in all 20 model runs. This
  matches the 1.2.1 documentation (`docs/failure-semantics.md`: "on Unix nothing
  kills them").
- **Partitions with free slots.** In 19 of 20 runs the model ran a task twice at
  the same time. The documentation describes the same window for half-open
  connections.
- **Fencing.** No invariant failed in 160 runs. That includes fenced results,
  unique leases, no requeue after cancel, and fenced publication.

The owner asked, on 2026-12-20, for the next campaign to "establish real-system
differential verification". It should start with ComputeMesh's cancellation,
worker-loss recovery, stale leases and artifact publication, compare Chronos's
predicted behaviour with actual runtime experiments, and turn discrepancies into
CodeProof regression contracts.

Constraints that remain in force:

- **No sockets in Chronos.** Chronos opens no sockets and starts no processes
  (CLAUDE.md; [ADR-0045](0045-intelligenceos-reliability-engine.md) §4). The
  Rust port stays standard library only.
- **The real tests belong to ComputeMesh.** ADR-0045 and
  `CHRONOS_STARTUP_INTEGRATION.md` §8 say differential tests against real
  processes "belong to ComputeMesh's own repository, under its review".
- **Evidence classes stay distinct.** ADR-0045 §3 names four classes. A local
  run of ComputeMesh is not a production observation.
- **Untouched.** Java v1.29, its fixtures and its datasets do not change. The
  model's existing `computemesh-1.2.1` behaviour and its benchmark bytes do not
  change either.

What the real code offers, from a read-only inspection of `4108eea`:

- **An in-process harness.** `tests/mesh.rs` and `tests/artifacts.rs` start a
  real coordinator and real workers inside one test process. They use TLS
  sockets on `127.0.0.1` and run real child processes.
- **Tests already cover parts of the four areas:**
  - `cancel_kills_running_processes`;
  - `survives_worker_crash_mid_job`;
  - `silent_worker_is_evicted_by_heartbeat_timeout`;
  - `a_stale_lease_cannot_publish_outputs`;
  - `worker_killed_during_upload_reruns_and_only_the_accepted_lease_publishes`;
  - `restart_keeps_identity_credentials_and_unfinished_work`.
- **What the in-process harness cannot do.** It crashes a worker with
  `JoinHandle::abort()`, which drops the worker. `kill_on_drop` then kills its
  children. That is an orderly exit, not a process crash, so the harness cannot
  reproduce the orphans that the model and the documentation predict. A real
  crash needs the worker as its own operating-system process (`cmesh`, from
  `src/bin/cmesh.rs`), killed with SIGKILL.
- **Unreleased branches.** `release-1.2.2`, `release-1.2.3` and `rc/1.3` exist
  but are not released. The model was read from `v1.2.1`.

## Decision

### 1. Division of labour

| Side | Owns | Never does |
|---|---|---|
| **Chronos** (this repository, `rust/`) | Predictions from the model, the comparison, the reports, and the model-side contracts | Opening a socket, starting a ComputeMesh process, reading ComputeMesh's databases |
| **Harness** (ComputeMesh's tree, see Q1) | Starting real processes, injecting real faults, observing from outside, writing observation files | Deciding pass or fail; changing ComputeMesh's behaviour to make a comparison agree |
| **The owner and reviewers** | Accepting harness changes, regression contracts and acceptance pins | — |

The two sides exchange **files only**. Chronos reads an observation file as it
reads a scenario file: as data, checked strictly.

### 2. Pinned revision

- **The first campaign targets `v1.2.1` (`4108eea`).** This is the revision the
  model was read from. A discrepancy against another revision would mix model
  error with code change.
- **Another revision needs its own pin.** The model must be re-read against it,
  and the result is a new model name (`computemesh-1.2.3`, say), under its own
  ADR. An observation file names the revision it ran. `compare` refuses a
  prediction and an observation whose revisions differ.

### 3. What is compared: properties, not traces

A real run is not deterministic. Operating-system scheduling, TLS handshakes
and wall-clock timers decide the order of events, so a real trace cannot match
a model trace byte for byte. The comparison is therefore over **properties**,
and a prediction is a **set**:

- **Building a prediction.** `predict` runs a scenario over a declared sweep:
  seeds, jitter, and the timing perturbations listed in the scenario. It records
  every outcome the model produced and, for each property, whether it held in
  all runs, failed in all runs, or varied.
- **Reading an observation.** Each real run gives one outcome and the
  properties that could be observed from outside.
- **The verdict per property:**

  | Verdict | Meaning |
  |---|---|
  | `agree` | The observed value is in the predicted set. |
  | `reproduced` | The model predicted a failure (a failed hypothesis, a run overlap, an orphan) and the real run showed it. This is the strongest evidence the campaign can produce. |
  | `discrepancy` | The observed value is outside the predicted set. For example, a property held in every model run but failed in the real run, or a failure the model always produced never appeared after the declared number of real runs. |
  | `not_observable` | The harness cannot see this property from outside. |
  | `not_exercised` | The run never reached the situation the property is about. |

- **Not reproducing a predicted failure** is reported with the number of real
  runs tried. It becomes a `discrepancy` only when the prediction says the
  failure occurs in every run, as H4 does after a worker crash.

The properties are ADR-0047's eleven invariants, H1–H4 and the measurements,
restricted to what a black box can see (see §5). They keep the identifiers the
checker uses (`i3`, `H4`, and so on).

### 4. The four areas and their first scenario families

| Area | Real fault or action | Properties compared |
|---|---|---|
| Cancellation | `cmesh cancel` while tasks run; cancel then coordinator crash and restart | i7 (no requeue after cancel), i8 (acknowledgment after commit, through restart), final statuses `Cancelled`, abort reaches the processes (no task process left), H3 for the cancel |
| Worker-loss recovery | SIGKILL of a worker process with tasks running; repeated loss up to the 5-loss bound | Requeue at the front, `attempt` numbering, `losses ≤ 5` (i6), final statuses, **H4 orphans** (expected `reproduced`), rerun count |
| Stale leases | SIGSTOP then SIGCONT of a worker past the heartbeat timeout; a half-open partition through a relay (below) | i3 (stale results ignored), i4 (unique leases), i5 (one terminal outcome per lease), run overlap (expected `reproduced` with a free slot), the late result's fate |
| Artifact publication | Worker killed during upload; coordinator crash and restart between candidate and publication | i10 (only an accepted lease publishes; no candidate after reconciliation), i11, H2 (published outputs match the record) |

Fault mapping, and the faults left out:

| Model fault | Real counterpart | Status |
|---|---|---|
| `crash` of a worker | SIGKILL of a separate `cmesh` worker process | in scope |
| `crash` of the coordinator, then `recover` | SIGKILL of the coordinator process, restarted on the same state directory | in scope |
| A frozen worker (no model fault today) | SIGSTOP / SIGCONT | in scope; the model gets a matching fault only through its own ADR |
| `partition` / `heal` | A TCP relay in the harness between worker and coordinator, which stops forwarding in both directions without closing either socket (half-open) | in scope; a relay, not `iptables`, so no root and no host network change |
| `power-loss` | — | **out of scope.** It cannot be produced safely on a development host. The model's H2/H3 predictions under `synchronous=NORMAL` stay simulated results. |
| `batch_fail` | — | **out of scope.** It would need a fault-injecting filesystem or a change to ComputeMesh. |
| `loss`, `jitter` | — | **not reproduced.** TCP hides loss. The model's TCP abstraction is itself part of what is being tested. |

### 5. Observation without instrumentation

The first campaign changes no ComputeMesh source. The harness observes only what
a user or operator could see:

- the client API's job and task views: status, attempt, worker, lease, with a
  poll interval written in the file;
- the hub's pins, read after the coordinator has stopped, from a copy of its
  state directory;
- the process table, sampled for each task's process group, for orphans;
- its own fault injections, with wall-clock times.

Some properties need events that only the coordinator sees, such as the exact
moment of an assignment. These are `not_observable` in the first campaign.
Adding trace hooks to ComputeMesh is a separate proposal for its owner.

### 6. Two new file formats and two commands in Chronos

| Item | Content |
|---|---|
| `chronos-prediction/1` | Scenario digest, model name and source revision, the sweep, each property's predicted set, the outcome set, measurement ranges, and evidence class `simulated result` |
| `chronos-observation/1` | Written by the harness. ComputeMesh revision, harness revision, host OS and toolchain, the scenario it realized and how ticks became wall-clock time, the injected faults, the observed outcome and properties, and evidence class `implementation test (ComputeMesh, local host)` |
| `predict SCENARIO DIR [runs=N]` | Writes a prediction and a `chronos-evidence/1` manifest. |
| `compare PREDICTION OBSERVATION... DIR` | Writes a `chronos-differential/1` report with one verdict per property per run, plus a manifest. Exit 0 with no discrepancy, 1 with one, 2 for a refused file. |

Rules for these formats:

- **Strict reading.** Both formats are read strictly, as the scenario file is
  (ADR-0046).
- **Volatile fields are kept apart.** Wall-clock times and host details go in
  a separate section, as in the evidence manifest (ADR-0042). They never enter
  a digest that a comparison relies on.
- **Durations are not performance.** No duration in an observation is reported
  as performance. Times exist only to place faults and to show that a timeout
  was crossed.

**Timing.**

- The model's tick is 250 ms of simulated time (ADR-0047). The harness runs
  ComputeMesh with its real constants, except those its configuration exposes,
  such as the coordinator's `heartbeat_timeout`.
- The prediction is computed for the constants the real run used. If the model
  needs a constant it does not take today, that is a model change with its own
  version, never an edit of `computemesh-1.2.1`.

### 7. From a discrepancy to a contract

Every discrepancy is triaged into exactly one of four kinds, recorded in the
experiment note with its evidence:

1. **Model error.** The model is fixed under a new model version and ADR, and a
   Chronos `contract` (ADR-0048) is saved, so the old behaviour cannot return
   unnoticed.
2. **Harness error.** The harness is fixed. Nothing about ComputeMesh is
   claimed.
3. **Under-specified prediction.** Nondeterminism the sweep did not cover. The
   sweep is widened, and the widening is recorded with its reason. A
   prediction is never widened just to absorb a discrepancy that has another
   explanation.
4. **Real defect, or a gap in ComputeMesh's documentation.**
   - **The test.** A failing ComputeMesh test reproduces it without Chronos.
     This is the CodeProof regression contract: a CodeProof policy rule
     requires the test to pass, so the policy fails until a fix lands.
   - **How it is proposed.** The test and the policy rule go to ComputeMesh
     only as a draft for its owner. An agent never merges it, never fixes
     ComputeMesh in the same change, and never edits an acceptance pin.

A `reproduced` prediction (H4 orphans, for example) is not a defect by itself.
ComputeMesh documents orphans on Unix. Whether to change that behaviour is the
owner's decision.

### 8. Milestones

Each milestone is finished and verified before the next starts:

| Milestone | Content | Where | Needs |
|---|---|---|---|
| **D1** | `chronos-prediction/1`, `chronos-observation/1` and `chronos-differential/1`; `predict` and `compare`; tests with hand-written observation fixtures. No real run. | Chronos | this ADR accepted |
| **D2** | The harness: separate `cmesh` processes, SIGKILL, SIGSTOP and SIGCONT, the relay, the observer, observation files; one smoke scenario per area on `v1.2.1` | per Q1 (ComputeMesh draft PR) | Q1–Q3; **done**, without SIGSTOP/SIGCONT |
| **D3** | Cancellation and worker-loss campaign; EXP note with every verdict | both | D2; **done** (EXP-0049) |
| **D4** | Stale-lease and artifact-publication campaign, including coordinator restart; EXP note | both | D3; **done** (EXP-0050) |
| **D5** | Triage of every discrepancy into §7's kinds; drafts of regression contracts for real defects; a summary report | both | D4 and the owner's review; **done** (EXP-0051) |

## D1 as built (2026-12-20)

**Where it lives.** The code is `rust/src/differential/` (formats, outcome,
verdicts) and `rust/src/app/differential_run.rs` (commands and bundles). The
scenarios and fixtures are in `rust/differential/`. Like I1–I6 it is Rust only,
uses the standard library only, and starts no process.

**`predict SCENARIO DIR [runs=N]`.** N runs from 1 to 1000, 20 by default.

- **Scenarios.** A ComputeMesh scenario only; a Raft scenario is refused.
- **The sweep.** It runs seeds `seed` to `seed + N − 1`.
- **The prediction records:**
  - every distinct **outcome**, meaning each task's final status as
    `JOB:LETTERS`, rebuilt from the trace's notes as a client would list it.
    A start forgets all but what it restores, and a cancel turns a job's
    unfinished tasks `C`;
  - each check's pass, fail and not-exercised counts, read as `holds`,
    `fails`, `varies` or `not_exercised`;
  - each measurement's minimum and maximum.
- **The bundle** has one `prediction` artifact. `verify-evidence` reads it back
  strictly.

**`compare PREDICTION OBSERVATION... DIR`.**

- **Refusals, exit 2:**
  - a different 40-hex revision;
  - a different scenario digest;
  - an unknown property or measurement;
  - two observations with one name;
  - any malformed file.
- **The verdicts:**
  - a status the model produced in some run gives `agree` (a pass) or
    `reproduced` (a failure); any other status is a `discrepancy`;
  - a property the file omits is `not_observable`;
  - an outcome outside the predicted set, or a measurement outside its range,
    is a `discrepancy`.
- **Output.** It writes `NAME-differential.json` (`chronos-differential/1`),
  `NAME-differential.csv` and a manifest, and exits 1 with any discrepancy.

**Three choices made while building, beyond the text above:**

1. **The sweep varies the seed only.** The scenario's own jitter and loss
   apply to every run. The timing perturbations of §3 need a model parameter
   that does not exist yet. They are deferred to a model version of their own,
   as §6 requires.
2. **Tick measurements are refused in observations.** Measurements in
   simulated ticks (`*_ticks`) cannot be compared with wall-clock runs, so only
   counts are compared. Predictions still record tick ranges, for reading.
3. **A second evidence class, `fixture (hand-written, no real run)`.**
   Observation files may carry it as well as `implementation test (ComputeMesh,
   local host)`. The two fixtures in `rust/differential/` use it, the report
   names it, and `compare` prints that such files say nothing about ComputeMesh.

**The four scenario families of §4:** `cancel-running`, `worker-kill`,
`stale-partition` and `publish-restart`. Their 20-seed predictions, which are
simulated results:

| Scenario | Outcome | Notable predictions |
|---|---|---|
| `cancel-running` | `1:CCCCCC` in 20 of 20 | i7 holds |
| `worker-kill` | `1:SSSSSSSSSSSS` in 20 of 20 | H4 fails in all 20; 1–2 orphaned runs |
| `stale-partition` | `1:SSSS` in 20 of 20 | 2 tasks run twice at once (14 ticks in total) |
| `publish-restart` | `1:SSSSSS` in 20 of 20 | i10, i11 and H2 hold; 1–6 reruns; 0–3 results lost to the restart |

**Verification**, at the commit that records D1:

- `cargo fmt --check` and `cargo clippy --release --all-targets -D warnings`
  are clean.
- `cargo test --release` passes 629 unit tests, 11 of them new, and 82 parity
  tests.
- Each new test was checked to fail for the right reason: accepting a pass the
  model never produced made 3 of them fail.
- These are implementation tests of Chronos. No real ComputeMesh run has been
  made.

## D2 as built (2026-12-20)

**The owner's answers.**

- **Q1.** The owner answered "Draft PR in ComputeMesh". The harness is
  `tests/differential/` on ComputeMesh branch `claude/differential-harness`,
  proposed as the draft pull request Marioiubas/computemesh#16. An agent never
  merges it.
- **Q2 was taken as implied by Q1.** ComputeMesh was built and run only inside
  this session's container, on `127.0.0.1`, with its locked crates.
- **Q3 was taken as the recommended default, `v1.2.1`.** No other revision was
  run.

The owner can overturn either assumption. Q4 and Q5 are open.

**What it is.** Four `#[ignore]` tests, one smoke scenario per area of §4, run
separate `cmesh` processes. They need no change in `src/`, and no dependency
that the tree lacks. ComputeMesh's CI compiles them and runs none of them.

| Area | Real fault |
|---|---|
| cancellation | `cancel` from an admin client |
| worker loss | `SIGKILL` of a worker process, then a restart with its name and state directory |
| stale leases | a TCP relay that stops forwarding and closes nothing, then heals |
| artifact publication | `SIGKILL` of a `--durable-fsync` coordinator, then a restart on its state directory and port |

**Three choices.**

1. **Observation stays outside the system.**
   - Each task writes a `pid-INDEX-ATTEMPT-PID` file.
   - A monitor samples the process table every 100 ms.
   - Outputs are read as `cmesh fetch` returns them.
   - A property that cannot be seen this way is left out, and so reads
     `not_observable`. i3 is a proxy, and i4 and i6 are partial. Its README
     says so.
2. **The pinned revision is earned, not declared.** The harness writes
   `4108eea…` only when `src/`, `Cargo.toml` and `Cargo.lock` equal it.
   Otherwise it writes the current commit, and `compare` refuses the file.
3. **Default timings, 1 tick = 250 ms.** ComputeMesh runs with its own
   defaults, which are the constants the model reads in ticks. So no timing is
   changed to fit the model.

**Results.** [EXP-0048](../06-experiments/EXP-0048-computemesh-differential-smoke.md)
has one run per scenario. These are implementation tests on one host.

- cancel-running and publish-restart agree everywhere they are observable.
- worker-kill reproduces H4: two task processes outlived the killed worker.
- stale-partition has three count discrepancies. The real scheduler placed one
  task, not two, on the cut-off worker. The preliminary reading is kind 3 of
  §7; D5 decides.
- A first, exploratory run found a harness error (kind 2). It was fixed before
  the recorded run.

**Not done in D2.** `SIGSTOP`/`SIGCONT` is in none of the four scenarios, so it
moves to D3–D4, with repeated runs.

**Verification.**

- ComputeMesh's own `cargo test` passed at `4108eea` before the harness.
- With the harness:
  - `cargo fmt --check` and `cargo clippy --release --all-targets -- -D
    warnings` are clean;
  - `cargo test --release --test differential` reports four tests ignored;
  - the `--ignored` run passed in 137.65 s.

## D3 as run (2026-12-20)

**Scope.** Ten real runs each of `cancel-running`, `worker-kill` and a new
`worker-stop` (`SIGSTOP` past the eviction, then `SIGCONT`). This adds the
`SIGSTOP`/`SIGCONT` mapping that D2 left out.

**One choice.** The model has no pause fault, so `worker-stop.json` models the
freeze as a partition of the worker, its nearest fault. The file and the
harness README both say how a freeze differs from a partition:

- a frozen worker runs no timer of its own;
- its task processes keep running.

A pause fault in the model would be a new model version and ADR. The campaign
gave no reason for one.

**Results.** [EXP-0049](../06-experiments/EXP-0049-computemesh-cancel-and-worker-loss.md)
has 30 runs, harness `d32a620`, Chronos `f4793d9`:

- 0 discrepancies in all 30 runs;
- cancel finality (i7) held 10 of 10;
- H4 was reproduced 10 of 10, with 2 task processes outliving every killed
  worker;
- every freeze reran exactly the frozen worker's 2 tasks, as predicted.

The differences from the partition stand-in were only in timing, which is not
compared:

- the frozen worker gave up at once on resume;
- its tasks finished unaware while it was frozen.

These are implementation tests on one host.

## D4 as run (2026-12-20)

**Campaign.** Ten real runs each of `stale-partition` and `publish-restart`,
harness `d32a620`. publish-restart agreed in all 10. h3 held, and the epoch
rose every time. stale-partition again had count discrepancies: 21, in 7 of
10 runs.

**Explanation.** Reading both schedulers showed that they follow the same rule:
the most free slots wins, and ties go to the lowest worker id. Ids follow join
order. The scenario's workers join as n2, n3, n4, but the harness started them
at once, so the worker behind the relay usually joined later and got one task
instead of two.

**Change and control.** Harness `3114ac3` makes workers join in order, checks
that order and records it. Ten control runs then agreed on every count.

**Status of the discrepancy.** It is §7's kind 2, a harness error, not a model
error or a ComputeMesh defect. D5 records it as such. No prediction was
widened.

**Results.** [EXP-0050](../06-experiments/EXP-0050-computemesh-stale-leases-and-publication.md).
These are implementation tests on one host.

## D5 as run (2026-12-20)

**Owner's go-ahead.** The owner said "Start D5".

**Triage.** I read every committed differential report and listed each
`discrepancy` verdict: 24 verdicts, from two scenario runs. I added the one
harness error found in D2's exploratory run, which was never recorded as data.
All three items are §7's kind 2, harness errors:

| Item | What went wrong |
|---|---|
| T1 | i3's proxy compared against the wrong counter. |
| T2, T3 | Workers joined in a race, which changed tie-broken placement. |

There are no model errors (kind 1), no under-specified predictions (kind 3)
and no real defects (kind 4). The table is `data/exp-0051/triage.csv`.

**No regression contract.** §7 drafts one only for kind 4, so none is drafted,
no failing test goes to ComputeMesh, and Q4 does not yet arise.

**Confirmation.** The four scenarios not yet run at the final harness,
`3114ac3`, ran ten times each. All 40 runs agreed, with H4 reproduced in 10 of
10. With EXP-0050's control, all five scenarios now have ten runs each at one
harness revision: 550 `agree`, 10 `reproduced`, 0 discrepancies.

**Facts for the owner, not defects.**

- H4 orphans are documented behaviour.
- After a coordinator restart, a rerun repeats `CMESH_ATTEMPT=1`. The
  documentation implies this but does not state it, and fencing is by lease,
  not by attempt.

**Results.** [EXP-0051](../06-experiments/EXP-0051-computemesh-differential-summary.md).
These are implementation tests on one host. The draft pull request
Marioiubas/computemesh#16 stays a draft, and is never merged by an agent.

## The owner's answers to Q4 and Q5 (2026-12-20)

These are the owner's answers, recorded as given. They amend §7 and complete
§8.

**Q4: who reviews regression contracts?** They need independent review, with
the work divided as follows:

**Changed 2026-12-24 by the owner:** an AI agent that wrote neither side is enough for the independent review ([ADR-0071](0071-ai-review-counts.md)).

| Party | Role |
|---|---|
| **Chronos** | Owns the failure scenario, the deterministic reproduction, the invariant's definition and the minimisation of the counterexample. |
| **The affected repository's maintainer** | Reviews whether the contract represents the real implementation's intended behaviour. |
| **CodeProof** | Independently verifies the reproducibility, the integrity of the evidence, and whether the regression test really detects the reported defect. |
| **The owner** | Resolves disputed semantics, and approves changes to canonical cross-repository contracts. |

**Q4: may a draft pull request carry a failing test?** Yes, as part of a
test-first regression workflow, if the failure is reproducible, documented and
linked to its underlying defect. Four rules hold:

- required CI checks must report the actual failure;
- the pull request is not merged while required regression tests fail;
- agents never weaken assertions, change expected outcomes, or bypass CI to
  get a pass;
- an agent's self-review is never independent acceptance or human signoff.

D5 drafted no contract, because nothing was kind 4. These rules apply to the
next one.

**Q5: should the harness's CI keep observation files?** Yes, as downloadable
artifacts on both successful and failed runs. Failed runs matter most, because
they keep counterexamples and diagnostics.

A bundle includes, where they apply:

- raw observation files;
- execution traces;
- failure schedules and seeds;
- invariant violation reports;
- the regression contract's id and version;
- the repositories' commit SHAs;
- an environment manifest;
- a SHA-256 manifest;
- reproduction commands.

**As implemented for Q5** (ComputeMesh draft pull request #16, commit
`cfa120d`):

- **The workflow.** `.github/workflows/differential.yml` runs the harness on
  Linux, for pull requests that touch the harness or the code, and on demand.
  A failing test fails the job.
- **The bundle.** Either way, `tests/differential/ci-bundle.sh` completes a
  bundle, which is uploaded for 90 days. It holds:
  - the observation files;
  - the coordinator and worker logs and the harness's output, as the
    execution traces;
  - `environment.json`, with commit SHAs, runner and toolchain;
  - `REPRODUCE.md`;
  - `SHA256SUMS`.
- **What the bundle's README says does not apply to a real run:**
  - there is no seed, and the fault schedule is each observation's
    `injected`;
  - invariant reports are the harness's per-property results and assertion
    messages, while verdicts against a prediction come from Chronos `compare`;
  - no regression contract exists yet, so `regression_contracts` is empty.

## Alternatives

- **Chronos runs ComputeMesh itself.** That needs sockets, processes and
  ComputeMesh's dependencies inside Chronos, which breaks the standard-library
  rule and ADR-0045 §4. Rejected.
- **Compare traces event by event.** Wall-clock nondeterminism makes exact
  matching meaningless, and a tolerance window would hide real reorderings.
  Rejected for properties over predicted sets.
- **Use only the existing in-process tests.** They are good regression tests,
  but `abort()` is an orderly drop, not a crash, so they cannot see orphans.
  Kept as a baseline that D2 must not break.
- **Instrument ComputeMesh first.** Instrumentation would make more properties
  observable, but it changes the system under test and needs its owner's
  review. Deferred until the black-box campaign shows which properties matter.
- **Partition with `iptables` or network namespaces.** These are closer to a
  real network fault, but they need root and change the host. A relay is
  enough for the half-open case ComputeMesh documents. Deferred.
- **Target the newest candidate (`rc/1.3`).** It is unreleased and unread, and
  it is not what the model describes. Deferred to its own pin.

## Consequences

**Benefits.**

- **The model's main claims become checkable on the code.** That covers
  fencing, front requeue, cancel finality and fenced publication.
- **A disagreement is useful whichever side is wrong.** It finds either a model
  error or a code fact.

**Costs and limits.**

- **What a real run is.** It is an implementation test of ComputeMesh on one
  host. It is not a production observation, and not a benchmark.
- **Power loss and storage-batch failure stay simulated only.** These are the
  model's most striking H2/H3 results.
- **Black-box observation leaves some invariants `not_observable`.**
- **A real run is not reproducible bit for bit.** Its file records what
  happened, not a seed that replays it.
- **Building ComputeMesh pulls its locked crates.io dependencies.** That
  affects the harness only. Chronos stays standard library only.

**Reversal.** D1 adds formats and commands without changing any existing
output, so it can be removed. The harness lives outside Chronos.

## Validation

- **D1.** Unit and command tests for both formats. Hand-written observations
  must produce each verdict: `agree`, `reproduced`, `discrepancy`,
  `not_observable`, `not_exercised`. A prediction and an observation of
  different revisions must be refused.
- **D2.** Each fault mapping is shown to do what it claims:
  - SIGKILL leaves the worker's task processes alive on Linux;
  - SIGSTOP crosses the heartbeat timeout;
  - the relay keeps both sockets open while forwarding nothing.

  ComputeMesh's own `cargo test` stays green at the pinned revision.
- **D3–D4.** EXP notes record the actual commands, revisions, host, run counts
  and every verdict, including `not_observable` ones. Results are reported as
  measured on the runs made, never as general guarantees.

## Questions for the owner

1. **Where does the harness live?** Recommended: a `tests/differential/`
   directory and a small binary in ComputeMesh, proposed as a draft pull
   request on a branch from `v1.2.1` and never merged by an agent. The
   alternative is a separate private repository that depends on ComputeMesh by
   revision.
2. **May this cloud session build and run ComputeMesh `v1.2.1`?** That means
   fetching its locked crates and running real coordinator and worker
   processes and their child tasks on `127.0.0.1` inside the session's
   container.
3. **Is `v1.2.1` the right first target?** The alternative is a candidate
   branch, after a re-read and a new model version.
4. **Who reviews regression contracts** before they go into a CodeProof
   policy, and may a draft pull request to ComputeMesh carry a failing test?
   *Answered 2026-12-20; see
   [the owner's answers](#the-owners-answers-to-q4-and-q5-2026-12-20).*
5. **Should the harness's CI keep observation files as downloadable
   artifacts?** *Answered 2026-12-20: yes, on success and on failure, as a
   bundle; see [the owner's answers](#the-owners-answers-to-q4-and-q5-2026-12-20).*

## Relationships

- Builds on [ADR-0045](0045-intelligenceos-reliability-engine.md) §3–4,
  [ADR-0046](0046-scenario-interface-and-reports.md),
  [ADR-0047](0047-computemesh-model.md),
  [ADR-0048](0048-codeproof-acceptance-reports.md) and
  [ADR-0049](0049-fault-exploration-and-minimization.md).
- Evidence: [EXP-0044](../06-experiments/EXP-0044-computemesh-model.md)
  (model only) and [EXP-0048](../06-experiments/EXP-0048-computemesh-differential-smoke.md)
  (D2: one real run per area) and
  [EXP-0049](../06-experiments/EXP-0049-computemesh-cancel-and-worker-loss.md)
  (D3: ten runs each of three scenarios) and
  [EXP-0050](../06-experiments/EXP-0050-computemesh-stale-leases-and-publication.md)
  (D4: ten runs each of two scenarios and a control) and
  [EXP-0051](../06-experiments/EXP-0051-computemesh-differential-summary.md)
  (D5: triage and a confirmation run); implementation tests on one host.
- Supersedes nothing. `CHRONOS_STARTUP_INTEGRATION.md` §8's row "Differential
  testing against real ComputeMesh — in ComputeMesh, with its review" stays
  true. This ADR adds the Chronos half and proposes the harness half.
