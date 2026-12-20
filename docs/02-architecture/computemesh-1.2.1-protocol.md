---
title: "ComputeMesh 1.2.1: the coordination protocol, as read for a Chronos model"
type: reference
status: draft
created: 2026-12-19
updated: 2026-12-20
tags: [chronos]
---

# ComputeMesh 1.2.1: the coordination protocol, as read for a Chronos model

This note is the source record for the planned ComputeMesh model (I3,
[ADR-0045](../05-decisions/0045-intelligenceos-reliability-engine.md)).

- **Evidence class:** modeled behavior, read from source. I3 simulates it
  ([ADR-0047](../05-decisions/0047-computemesh-model.md),
  [EXP-0044](../06-experiments/EXP-0044-computemesh-model.md)); the model's
  results are simulated results about the model, not about ComputeMesh's code.
- **Source:** `github.com/Marioiubas/computemesh` at
  `4108eea9b005a4f7e371ad1a6b31079a436375e6` (v1.2.1), read-only, 2026-12-19.
  Paths are relative to that repository.
- **Method:** an agent made a first reading. Claude checked these claims
  against the files:
  - the lease layout;
  - `MAX_LOSSES`;
  - the result-fencing condition;
  - the publication comment;
  - the timing constants;
  - the roadmap and architecture notes on replication.

  Other line numbers are the agent's and should be checked before I3 relies
  on them.

## Actors

| Actor | Durable state | Volatile state |
|---|---|---|
| Coordinator (one process) | SQLite `state.db`: jobs, sparse task rows (status, attempts, losses, last result), `epoch`, `next_job`, submission keys, worker tokens | workers, sessions, reservations, in-flight leases, output budgets |
| Worker | none for coordination | session, running tasks keyed `(job, slot, lease)` |
| Client (`cmesh`) | none | one `request_id` per submission, retried once |
| Artifact hub (in the coordinator) | `index.db` (synchronous FULL): pins `job:<id>` and `candidate:<lease>`; blobs written temp, fsync, rename | uploads in progress |

`state.db` and `index.db` share no transaction. Publication is ordered after
the result's commit and reconciled at start.

## Messages

Connections are TLS 1.3 over TCP, FIFO on each connection, carrying JSON
frames with a length prefix. `PROTOCOL_VERSION` is 2; only an exact match is
accepted.

| Message | Direction | Fields that matter to a model |
|---|---|---|
| `HelloWorker` / `Welcome` / `Rejected` | W→C / C→W | worker resources; the assigned worker id and session secret |
| `Assign` | C→W | `job, slot, index, attempt, lease`, resources, `timeout_secs` |
| `Heartbeat` | both directions | `running` |
| `TaskDone` | W→C | `job, slot, attempt, lease, success`, `outputs` (a manifest) |
| `Abort` | C→W | `job, slot, lease` |
| `Submit` / `Submitted` | client→C / C→client | job, `request_id` / job id |
| `CancelJob` / `Ok` | client→C / C→client | job id |
| data plane: `PutBlob`, `PutManifest`, `Missing`, `Stored` | W→hub | carry `worker_id, session, lease` |

## The task state machine

States: Pending, Running, Succeeded, Failed, Cancelled.

1. **Submit.**
   - The job is committed first, and only then are its tasks created as
     Pending, then dispatched and acknowledged.
   - A failed commit gives "job not saved, nothing was run".
2. **Placement.**
   - Jobs are visited in id order, and each job's tasks in queue order.
   - Each task goes to the worker with the most free slots that fits it; ties
     go to the lowest id.
   - Slots, memory, and GPUs are reserved.
   - The task gets `lease = next_lease++` and
     `attempt = attempts + losses + 1`.
   - Nothing is written to disk at assignment.
3. **Completion.**
   - The result is fenced (below). Then the task's resources are released.
   - Success → Succeeded.
   - Failure → `attempts += 1`. The task becomes Failed when
     `attempts ≥ max(max_attempts, 1)` (3 by default); otherwise it is
     Pending at the back of the queue.
4. **Worker loss.**
   - The task's resources are released and `losses += 1`.
   - It becomes Failed at `MAX_LOSSES = 5` (`src/scheduler.rs:51`); otherwise
     it is Pending at the front of the queue.
5. **Cancel.**
   - Pending tasks become Cancelled.
   - Running tasks become Cancelled, keep their reservation, and are sent an
     `Abort`. The acknowledgment waits for the commit.
   - Nothing in a cancelled job is requeued.
6. **Restart.**
   - The epoch goes up by 1. Running tasks become Pending, which is not
     counted as a loss.
   - Unfinished tasks of a cancelled job become Cancelled.

**There is no lease duration, no lease renewal, and no retry backoff.** Task
timeouts are enforced by the worker.

## Fencing

- **Lease layout:** `lease = epoch << 40 | counter` (`src/persist.rs:35-38,
  228`). The epoch is persisted and goes up at each start.
- **A result is accepted** only if:
  - the sender's session is still registered;
  - its in-flight entry for `(job, slot)` carries exactly `r.lease`;
  - the task's worker and lease match;
  - the task's status is Running or Cancelled.

  Anything else is `Stale` and changes nothing (`src/scheduler.rs`,
  `complete`).
- A killed session processes none of the frames still queued for it.
- `Abort` is matched on `(job, slot, lease)`, so a late abort cannot stop a
  newer run.
- Data-plane requests need the session secret and a lease that is still
  running.

## Durability and publication

- **What is acknowledged after its commit:** `Submitted` and the cancel `Ok`.
- **What is never acknowledged:** task results. A coordinator crash can lose
  an accepted result, and the task then runs again (at least once).
- **When a job is flagged `durable`:** after the batch holding its finish mark
  commits.
- **How outputs are published:**
  1. Uploaded outputs are pinned `candidate:<lease>`.
  2. `job:<id>` is pinned for an accepted, successful result's manifest after
     its batch commits.
  3. At start, the coordinator reconciles: it publishes the candidates of
     committed successes and releases every other candidate.
- **Default sync:** `synchronous=NORMAL` survives a process crash but not
  power loss. `--durable-fsync` gives FULL.

## Timing constants

| Constant | Value |
|---|---|
| Worker heartbeat | 3 s (`src/worker.rs:82`) |
| Coordinator evicts a silent session | 15 s, checked every 3.75 s (`src/coordinator.rs:122`) |
| Worker drops a silent coordinator and kills its tasks | 20 s, checked every 3 s (`src/worker.rs:83`) |
| Worker reconnect backoff | 0.5 s, doubling to 10 s |
| Frame write deadline | 30 s |
| Default `max_attempts` | 3 |
| `MAX_LOSSES` | 5 |
| Group commit | up to 1024 batches; a failed transaction is retried batch by batch |

During a partition, a task can run on two machines for a few seconds.

- The coordinator evicts the cut-off worker 15 to 18.75 s after its last
  message.
- The cut-off worker kills its tasks 20 to 23 s after the coordinator's last
  message.
- If a new worker takes the task at once, the two runs overlap for up to
  about 8 s.

This is an estimate from the constants. I3 is to measure it in the model.

## Invariants for the model

1. One holder per running task.
2. Reservations equal the sum of in-flight entries and never exceed capacity.
3. A result changes state only under the sender's live session and its exact
   lease.
4. No lease value is issued twice, across restarts.
5. At most one accepted terminal outcome per assignment.
6. `attempts ≤ max(max_attempts, 1)` and `losses ≤ 5`.
7. A cancelled job is never requeued.
8. `Submitted` and the cancel `Ok` imply their commits.
9. After a restart, a job that was `durable` keeps its outcomes.
10. `job:<id>` pins only outputs of an accepted, successful lease. After
    reconciliation, no `candidate:` pin remains.
11. An ended lease adds no new candidate pins.

## Places the code may guarantee less than its documentation

These are hypotheses for I3 to explore, not findings:

- **A job can be `durable` with a result missing.** A result batch may fail
  alone while a later finish-mark batch commits (`src/persist.rs:163-167`, in
  its own comment).
- **Outputs can be published for a result that is not on disk.** They are
  published once their batch "has been committed (or has failed)"
  (`src/coordinator.rs:300-302`). After a restart, the old run's `job:` pins
  may remain beside the new run's.
- **An epoch could be reissued after power loss.** `bump_epoch` commits with
  NORMAL sync.

Replication: "A replicated, highly available coordinator" is under "Not
planned" (`ROADMAP.md`). `docs/architecture.md` rejects Raft for a tool
"whose typical cluster is 'my laptop, my desktop and a Mac mini'".
