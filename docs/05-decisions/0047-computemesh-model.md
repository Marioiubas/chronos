---
title: "ADR-0047 — A ComputeMesh 1.2.1 model with its invariants and hypotheses (I3)"
type: adr
status: accepted
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# ADR-0047 — A ComputeMesh 1.2.1 model with its invariants and hypotheses (I3)

## Context

[ADR-0045](0045-intelligenceos-reliability-engine.md) set milestone I3: a model of
ComputeMesh's coordination protocol, run on the Chronos network with seeded faults.
Each run's trace is checked against the protocol's invariants.

- The source record is
  [the protocol note](../02-architecture/computemesh-1.2.1-protocol.md). It was read
  from `github.com/Marioiubas/computemesh` at `4108eea` (v1.2.1), read-only.
- [ADR-0046](0046-scenario-interface-and-reports.md) gave the scenario file, the JSON
  trace, and the invariant report. Its schema reserved `computemesh-1.2.1` as I3's
  model name.

The model must stay honest about what it is:

- It is **modeled behavior** built from a reading of the source. It is not the
  ComputeMesh code.
- A run of it is a **simulated result**.
- Nothing in it was measured on hardware, and nothing connects to a real
  ComputeMesh.

The ComputeMesh repository is not changed or built here.

## Decision

### Where the model lives

The model is a Rust module, `rust/src/computemesh/`, on the existing network
(`network::SimulatedNetwork`, one `Protocol`). It uses the standard library only.
The Java project does not change. Like the rest of I1–I6, this is Rust-only work, so
nothing is compared against Java fixtures.

| Part | Role |
|---|---|
| `scheduler.rs` | A port of `src/scheduler.rs`'s placement, completion, worker-loss, cancel and restore rules, with ComputeMesh's own unit tests ported. |
| `disk.rs` | `state.db` as a list of committed transactions, with a synced prefix. |
| `connection.rs` | A TCP-like session: ordered, retransmitted, broken by silence or a reset. |
| `coordinator.rs`, `worker.rs` | The two node behaviors. |
| `check.rs` | The trace checker and its measurements. |
| `scenario.rs` | The scenario's values, the network it builds, and its outputs. |

### Time

One tick is 250 ms, so every 1.2.1 constant becomes a whole number of ticks:

| Constant | Ticks |
|---|---|
| Worker heartbeat (3 s) | 12 |
| Worker idle timeout (20 s), checked at each heartbeat | 80 |
| Worker's wait for `Welcome` (10 s) | 40 |
| Coordinator ping (min(15 s / 3, 5 s)) | 20 |
| Eviction of a silent session (15 s), checked every 3.75 s | 60, every 15 |
| Reconnect backoff, 0.5 s doubling to 10 s | 2 → 40 |

### The scheduler, ported

The ported rules are:

- **Placement.** Jobs in id order. The most free slots wins; ties go to the lowest
  worker id. `lease = next_lease++` and `attempt = attempts + losses + 1`.
- **`complete`'s fence.** A live worker, its in-flight entry with exactly the
  result's lease, and a matching task worker, lease, and status Running or
  Cancelled; anything else is Stale.
- **Failures.** A failure requeues the task at the back until
  `attempts ≥ max(max_attempts, 1)`.
- **Worker loss.** Losses requeue at the front until `MAX_LOSSES = 5`, with held
  tasks visited in descending key order.
- **Cancel.** A cancel keeps running tasks' reservations and sends aborts.
- **Restore.** Running becomes Pending; a cancelled job's unfinished tasks become
  Cancelled; `next_lease ≥ max stored lease + 1`.

Omitted and recorded as such:

- memory, GPUs, tags, and tasks of more than one slot (every task takes one slot);
- dependencies and `inputs_from`;
- idempotency keys and client retries;
- tokens, TLS, and protocol versions;
- job garbage collection;
- output budgets.

### Sessions: a TCP-like connection

ComputeMesh frames travel on TCP, which is FIFO and reliable on a live connection.
The Chronos network delivers single messages that jitter can reorder and that loss
and partitions drop. Each worker session is therefore a connection numbered by the
worker. It works like this:

- **Frames.** Every frame carries a sequence number and a cumulative
  acknowledgment.
- **Receiving.** The receiver takes only the next frame in order: go-back-N, no
  reordering buffer. It acknowledges each frame it takes at once.
- **Retransmission.** A sender resends everything unacknowledged when its
  retransmission timer fires. The timer starts at 1 tick and doubles to 480 ticks
  (120 s), as Linux's RTO backs off. A session can therefore outlive a partition
  shorter than the timeouts, as a real one can.
- **Resets.** A frame for a connection the receiver does not know is answered with
  a `Reset`, as an RST is. An evicting coordinator sends one `Reset`.

Process deaths are modeled from the fault schedule, which the model knows:

- **The other side sees EOF.** When a node's process crashes (`crash`), every peer
  holding a connection to it gets an `Eof` input one link latency later. This
  stands for the operating system closing the sockets.
- **Connections are refused.** A worker that connects while the coordinator's
  process is down, but its machine is up, gets a refusal after one round trip.
- **Power loss sends neither.** After a `power-loss`, the peers find out only
  through silence.

### State, durability, and the hub

**The persister**

- Queued batches are committed as one group `commit` ticks after the first one
  is queued (`commit=1` by default).
- A batch is bad with probability `batch_fail` per mille, drawn from the
  coordinator's disk stream when the batch is queued. If a group holds a bad batch,
  each batch is applied on its own and only the bad ones are lost, as
  `persist::run` does.
- An acknowledgment waits for the outcome of its commit:
  - the client hears `Submitted` or the cancel `Ok` only on success;
  - a job is flagged durable only on success;
  - outputs are published on success or failure, as
    `persist_and_publish` does.

**The disk**

The disk holds:

- the epoch and `next_job`;
- job rows, with cancel and finish marks;
- task rows, with a running task stored as pending.

What survives depends on the sync mode and the fault:

| Fault | `sync=full` | `sync=normal` |
|---|---|---|
| Process crash | every committed transaction | every committed transaction |
| Power loss | every committed transaction | the transactions up to the last sync, plus a prefix of the later ones whose length is drawn from the disk stream |

With `sync=normal` the disk syncs after every `checkpoint` committed transactions
(8 by default). This stands for SQLite's WAL checkpoints. `bump_epoch` is a
transaction like any other.

**The artifact hub**

The hub (`index.db`, synchronous FULL) is kept separately and survives every
fault. It holds pins: `candidate:<lease>` and `job:<id>`, each a set of leases.

- **Candidate pins.** A successful `TaskDone` pins `candidate:<lease>` before
  `complete`, but only while that lease is in flight on that worker, as the data
  plane requires.
- **Publication.** It pins `job:<id>` and releases the candidate.
- **Releases.** Other outcomes, and worker removal, release candidates. A stale
  result does not release a lease that is still held.
- **Restart.** A restart:
  1. bumps the epoch;
  2. restores the scheduler from the disk;
  3. reconciles: it republishes candidates whose lease is a committed success,
     releases every candidate, and drops `job:` pins of missing jobs.

**Workers**

- A worker draws each task's duration from `task_ticks` and its failure from
  `task_fail` per mille, on its own node stream.
- An abort kills the task and reports `TaskDone` with failure.
- The end of a session kills every task.
- A worker process crash leaves its tasks running as orphans until they finish.
  This is ComputeMesh's code as read: `kill_on_drop` and `process_group(0)` act only
  when the worker unwinds, and nothing sets a parent-death signal. A power loss
  kills them.

### The checks

`check.rs` reads only the trace (the notes the nodes record) and the fault list. It
does not read the model's internal state. Each check has a kind, recorded in the
report.

**Invariants**, as the protocol note numbers them:

1. **One holder per running task.** An `Assigned` while the task has a live
   holder fails.
2. **Reservations within capacity.** In-flight leases per worker never exceed its
   slots.
3. **Fenced results.** An accepted or released result names a lease in flight on
   exactly the sending worker, which is still registered.
4. **Unique leases.** No lease value is assigned twice in the whole run, restarts
   included.
5. **One terminal outcome per assignment.** At most one accepted or released result
   per lease, and no loss after one.
6. **Bounded counters.** `attempts ≤ max(max_attempts, 1)` and `losses ≤ 5` in every
   note.
7. **No requeue after cancel.** No assignment of a job after its cancel within the
   same incarnation.
8. **Acknowledgments follow commits.** `Submitted` and the cancel `Ok` follow a
   commit that held them.
9. **Durable outcomes survive.** A job flagged durable is restored after a restart
   with the same statuses, when no committed transaction was lost to a power loss
   and no batch had failed to commit. Otherwise the same comparison is reported
   under H3, with the cause. ComputeMesh promises durability across a process
   crash, and its `FinishMarks` documents the exception for a failed batch
   ("unless its own batch failed, which is logged").
10. **Publication is fenced.** A `job:` pin names a lease that was accepted as a
    success, or that reconciliation found as a committed success. After
    reconciliation no `candidate:` pin remains.
11. **No candidates for ended leases.** A `candidate:` pin is taken only for a
    lease in flight.

**Hypotheses** from the note. These are labelled `hypothesis` and are not
invariants:

- **H1 — Durable means on disk.** When a job is flagged durable, the disk holds
  the same statuses as memory, read as a restore would rebuild them: a stored
  running task comes back pending, and an unfinished task of a cancelled job
  comes back cancelled (a cancel stores no task rows).
- **H2 — Published outputs match the record.** At the end of the run, every
  `job:` pin names its task's recorded result, and no task has two pinned leases.
- **H3 — What is acknowledged or fenced survives a restart.** This covers:
  - acknowledged submissions;
  - acknowledged cancels;
  - durable jobs, when a power loss or a failed batch excuses them from i9;
  - epochs, which must strictly increase;
  - job ids, none acknowledged twice.
- **H4 — No orphans.** No task process outlives its worker's session.

**Measurements**, recorded and never pass or fail:

- runs started, tasks run, and reruns;
- the ticks during which two runs of one task overlapped, the longest such
  overlap, and the tasks that overlapped;
- runs left as orphans by a worker process crash;
- accepted results that were later run again after a restart;
- restarts.

Runs are matched to their ends by lease.

A check with nothing to examine is `not_exercised`, as in ADR-0046.

### The scenario file

`chronos-scenario/1` accepts `"model": "computemesh-1.2.1"`. For this model:

| Key | Content |
|---|---|
| `scenario` | a one-word label |
| `seed` | as for Raft |
| `conditions` | `jitter` and `loss`; `drift` is refused |
| `cluster` | an object (defaults in brackets): `workers` (3), `slots` (2), `latency` (1), `commit` (1), `sync` (`normal`\|`full`), `checkpoint` (8), `batch_fail` (0), `task_ticks` (`"20-60"`), `task_fail` (0) |
| `horizon` | ticks to run (1200) |
| `workload` | entries `{"at": T, "submit": {"tasks": N, "max_attempts": M}}` or `{"at": T, "cancel": JOB}` |
| `faults` | entries `{"at": T, "kind": "crash"\|"power-loss"\|"recover", "node": "nK"}`, `{"at": T, "kind": "partition", "side": ["nK", ...]}`, or `{"at": T, "kind": "heal"}` |
| `description` | as for Raft |

Further rules:

- Unknown keys and values are refused.
- Faults and workload entries are at tick 1 or later.
- `workload`, `faults`, and `horizon` are refused for `raft`.
- A `cluster` must be text for `raft` and an object here.
- `Scenario::parse` reads the `model` first and hands the file to that model's
  reader; the Raft reader refuses a ComputeMesh file with a pointer to it.

Raft scenario files, and their bytes, are unchanged.

### Outputs

`scenario FILE DIR` writes a bundle for this model too:

- `NAME-trace.jsonl` (`chronos-trace-json/1`, now generic over the protocol);
- `NAME-invariants.json` (`chronos-invariants/1`);
- the `chronos-evidence/1` manifest.

What differs from a Raft bundle:

- **No run file.** `chronos-run/1` describes Raft runs only.
- **The trace digest** is the SHA-256 of the run's `chronos-trace/4` text: header,
  lines, and footer.
- **The report adds** `model_source` (`computemesh@4108eea`), a `kind` for each
  check, and `measurements`.
- **Its limitations** say the model is a reading of the source, not the code.

The exit status is 0 when every invariant holds and 1 when one fails. Hypothesis
results are reported but do not change the exit status. A hypothesis that does not
hold is a finding to examine, not a failed build. Raft reports keep their exact
bytes.

## Alternatives considered

- **Lose frames, as the network does.** A dropped `TaskDone` would leave a task
  Running for ever, because the coordinator ignores the heartbeat's `running`.
  That artifact does not exist on TCP. Rejected.
- **End a session at the first lost frame.** This is simpler, but it would break
  every session that a partition crosses, even a short one. Rejected in favour of
  retransmission.
- **Check the model's internal state** instead of the trace. That would be weaker
  evidence, because the checker would share the model's bugs. Rejected: the
  checker rebuilds holders, leases, and pins from the notes alone.
- **Build and run ComputeMesh itself** under fault injection. That would test the
  real code, but it needs real sockets and processes, which Chronos does not allow.
  It is also a separate, review-gated integration (ADR-0045).

## Consequences

- A model run can show that an invariant or a hypothesis fails in the model. That
  is a reason to read, and perhaps test, the real code. It is not a finding about
  ComputeMesh until it is reproduced there.
- I5 will generate `faults` lists for this model and minimize the failing ones.
- The model's deviations are listed under "Omitted" and in the report's
  limitations: one slot per task, no dependencies, no client retries, no job GC,
  and connection timing from a TCP abstraction.

## Evidence

[EXP-0044](../06-experiments/EXP-0044-computemesh-model.md) records the model's
tests and seeded sweeps.
