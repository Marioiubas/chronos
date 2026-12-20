---
title: "EXP-0053 — The ComputeMesh 1.3.0-rc.3 pin: the batch rules re-read, and every scenario predicted under both names (ADR-0053 E1)"
type: experiment
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# EXP-0053 — The ComputeMesh 1.3.0-rc.3 pin (ADR-0053 E1)

Milestone E1 of
[ADR-0053](../05-decisions/0053-computemesh-1.3-differential-campaign.md):
pin `computemesh-1.3.0-rc.3` to `101532e42e9cbb011858aa4f836abb805122bd1b`,
reuse the batch rules of `computemesh-1.2.1` only after a recorded re-read, and
predict every batch scenario under both names.

## Kind of evidence

- **The re-read** is a reading of source code, not a test of it. It can be wrong;
  E5's runs against rc.3 are what test it.
- **The predictions** are simulated results from the model, not measurements.
- `101532e` is a **campaign research pin**. It is not an acceptance or release
  pin and never stands in for one; Alpha 001's pins are untouched.

## Question

Does any change between `v1.2.1` (`4108eea`) and 1.3.0-rc.3 (`101532e`) alter
the behaviour of a **native batch job** that the model covers: leases, fencing,
requeue after a loss, the 5-loss bound, cancellation, publication, the
coordinator's timers, or the worker's? If none does, the two names can share
one set of rules.

## The re-read, file by file

`git diff --stat 4108eea 101532e -- src`: 17 files, +4640 −214
([source-diff-stat.txt](data/exp-0053/source-diff-stat.txt)). Every timing and
bound constant in `worker.rs`, `coordinator.rs`, `scheduler.rs`, `persist.rs`,
`transport.rs` and `connection.rs` is unchanged; `scheduler.rs` gains one,
`STABLE_RUN` (60 s), used only by service restarts.

| File | What changed | Effect on a native batch job |
|---|---|---|
| `scheduler.rs` (+444) | `restart_backoff` and `STABLE_RUN`; a task gains `replica`, `endpoint`, `crash_streak`; the job view gains endpoints and `restarts`; validation of services and isolation; `node_eligible` adds `service.is_none() \|\| SERVICES` and `isolation_served` (true for native); the 5-loss bound gains `&& job.spec.service.is_none()`; cancel also marks pending replicas; completion returns early for services; `schedule()` drains a `delayed` set that only services fill | **None.** Each change is gated on a service spec or a non-native tier |
| `coordinator.rs` (+39 −) | Housekeeping dispatches delayed service restarts; `Role::Worker` boxed; `set_worker_host`; replica status handling | **None** |
| `worker.rs` (+325 −) | The assign path adds a service port and supervision; process tree, broker and workspace handling; `detect_node_info`. A batch task still runs through `run_task_killable(t, n, None)`, that is `run_process(&task, worker, None, deadline, kill)`, as in 1.2.1 | **None** for the modelled behaviour |
| `persist.rs` (+2) | Test fields only | None |
| `storage.rs` (+26 −) | Migration v4 adds a `min_version` 1.3.0 row to `meta` | None |
| `protocol.rs` (+280 −) | New constants and fields for services, isolation and node information | None: the messages the model sends keep their meaning |
| `service.rs`, `isolation.rs` (+tests), `runtime.rs`, `hardware.rs`, `gpu.rs`, `doctor.rs` | New or reworked modules: services, isolation tiers, runtimes, hardware and GPU detection, `cmesh doctor` | Not modelled (the model gives every task one slot and has no services or tiers) |
| `cli_json.rs`, `bin/cmesh.rs`, `client.rs`, `lib.rs` | `computemesh.cli/v1` JSON, new commands, client plumbing | Not modelled; they matter to the harness (E2), not to the rules |

`transport.rs`, `connection.rs`, `hub.rs` and `transfer.rs` did not change.

**Conclusion of the reading:** no batch-job rule the model covers changed. The
two names share the rules. The name records the revision a prediction claims to
describe, so that `compare` accepts only observations of that revision.

## What was built (Chronos, Rust)

- `computemesh::Version` with `V1_2_1` and `V1_3_0Rc3`, each with a name and a
  source revision; `MODEL_RC3` and `MODEL_RC3_SOURCE`.
- A scenario's `model` chooses the version (`CmScenario.version`); an unknown
  ComputeMesh name is refused. `MODELS` lists three names.
- The version is threaded into the resolved scenario, the invariant report's
  `model` and `model_source`, the trace header, `scenario`'s evidence, and
  `predict` (so the prediction's `system_revision` is `101532e…`).
- Four tests: one name and one source per version; the same trace and checks
  under both names; an unknown name refused; an rc.3 prediction refuses a 1.2.1
  observation ("a different revision needs its own model") and accepts an rc.3
  one.

## Results

**Commands** (2026-12-20, Linux, rustc 1.97.0, Chronos tree `8397497` plus the
E1 change): `cargo test --release` in `rust/`, then `chronos predict` for each of
the seven batch scenarios in `rust/differential/`, once as committed and once
with only `model` changed to `computemesh-1.3.0-rc.3`, 20 seeds each.

- `cargo test --release`: **634 passed, 1 ignored**; parity **82 passed**.
- **Both names, every scenario: the same outcomes and the same properties**,
  run for run ([both-names.csv](data/exp-0053/both-names.csv)). The only
  differences are `model`, `model_source`, `system_revision` and the scenario
  file's name and hash.

| Scenario | Outcome, 20 of 20 runs |
|---|---|
| cancel-running | `1:CCCCCC` |
| cancel-then-worker-kill | `1:CCCCCC` |
| publish-restart | `1:SSSSSS` |
| stale-partition | `1:SSSS` |
| worker-kill | `1:SSSSSSSSSSSS` |
| worker-loss-bound | `1:F` |
| worker-stop | `1:SSSSSS` |

- **The committed 1.2.1 outputs are unchanged.** The 1.2.1 predictions made
  now are byte for byte the committed ones in `data/exp-0049/`,
  `data/exp-0050/campaign/` and `data/exp-0051/` (nine files compared).
- The rc.3 scenario files and predictions are kept in
  [data/exp-0053/](data/exp-0053/) for E5.

## Limitations

- **A reading, once, by the agent.** No independent reviewer has checked it.
  Services, isolation tiers and the CLI are outside the model and outside this
  claim; E4 adds services.
- **rc.4 (`98e8036`) is not pinned.** Its one commit changes only how service
  `restarts` is counted and documented (EXP-0052); pinning it is the owner's call.
- No comparison with rc.3 runs yet: that needs the harness on rc.3 (E2).

## Next

E2: the harness ported to `computemesh.cli/v1` on a new draft ComputeMesh pull
request from `101532e`.
