# Chronos in Rust

A port of the Java project to Rust, in progress ([ADR-0041](../docs/05-decisions/0041-rust-port.md)).
The Java project in `src/` stays authoritative; this tree uses the Rust standard library only.

```sh
cd rust
cargo test --release        # unit tests and the parity list
cargo run --release -- flood seed=42 jitter=3 loss=150
cargo run --release -- raft seed=7 jitter=3 loss=150
```

`tests/parity.rs` runs the binary and compares its output, byte for byte, with the Java golden fixtures in
`../src/test/fixtures/`. A command not yet ported exits with status 2.

| Milestone | Ported | Parity |
|---|---|---|
| R1 | `core` (`SimTime`, `NodeId`), `simulation` (scheduler, `SplitMix64`), 25 unit tests | `ordering` |
| R2 | `network` (topology, mesh, clocks, seeded links, timers, faults, inputs, controls, trace format), the flood scenario, 57 more unit tests | `flood` (the default), `flood seed=42 jitter=3 loss=150` |
| R3 | `consensus` (the Raft core with every option off: elections, replication, commitment, applying, recovery, and the invariant checks for them), the election scenario and the Raft demos' option parsing, 29 more unit tests | `raft` (options that turn a feature on are refused for now) |
| R4 | Client commands as input (a leader appends them, anyone else refuses them visibly), convergence, a leader among one side, the replication, partition, and stale-leader scenarios, 5 more unit tests and 5 more parity tests | `replicate`, `partition minority-leader`, `partition majority-leader`, `stale-leader` (feature options refused for now) |
| R5 | PreVote (v1.1, ADR-0012) and CheckQuorum (v1.2, ADR-0013): the pre-vote messages, the pre-candidate, the quorum timer; `prevote=` and `checkquorum=` run in every ported demo, 22 more unit tests, 2 more parity tests | `partition majority-leader prevote=on`, `stale-leader prevote=on checkquorum=on` |
| R6 | Clients on the network (v1.5, ADR-0016): request identities in log entries, the client messages, implicit sessions that ignore a repeated number, the leader's answer, the client with its three retry modes, clients in the cluster, the monitor's request checks, the client scenario, 23 more unit tests, 4 more parity tests | `client exactly-once`, `client at-least-once`, `client at-most-once` |
| R7 | Reads at the leader (v1.7, ADR-0018): the query messages and read modes, `LOCAL` answered at once, `READ_INDEX` held for a commit of the leader's term and a majority's echo of a probe round, refused when the leader steps down; reads by clients, retried with new numbers; the `Reads` judge and the monitor's read checks; the stale-read scenario, 19 more unit tests, 3 more parity tests | `stale-read local`, `stale-read read-index` |
| R8 | Leadership transfer (v1.8, ADR-0019): `TransferLeadership`, `TimeoutNow`, and the transfer notes; a leader refuses a transfer when it cannot hand over, stops taking clients (hinting the target), catches the target up, and sends one `TimeoutNow`; the target stands at once, even under PreVote; the transfer timer aborts it; the monitor's transfer checks, the `Transfers` monitor, and the `Timeline` replay (the first of `experiment`); the handover scenario's named-target variants, 28 more unit tests, 3 more parity tests | `handover transfer`, `handover lost-target` |
| R9 | Snapshots and log compaction (v1.9, ADR-0020): the `Snapshot` value with Java's printed form (sessions as ranges), the three snapshot notes, a whole `InstallSnapshot`; a server compacts at the threshold, a leader sends its snapshot to a peer that needs replaced entries, a follower installs one beyond its commit index (keeping a matching suffix), and a recovery restores it; the monitor's snapshot checks, the timeline's applied moves, the `snapshot=` node field, and the catch-up scenario; 17 more unit tests, 4 more parity tests | `catch-up`, `catch-up snapshot=8` |
| R10 | Membership changes one server at a time (v1.10, ADR-0021): configuration entries that take effect when appended, spares with an empty membership, a learner caught up in rounds of the minimum election timeout (ten at most), a change appended only once ready and after a commit in the leader's term, removals ready at once, a leader that removes itself stepping down once the change commits, refusals and aborts, the membership reloaded on truncation and snapshot install, and the vote lease (`leasevote=on`); the monitor's configuration discipline and committed membership; 29 more unit tests, 5 more parity tests | `membership add`, `remove`, `remove leasevote=on`, `remove-leader` |
| R11 | Client features (v1.11, ADR-0022): a window of operations in flight, each retried on its own timer, writes carrying the floor of their client's lowest unanswered write, sessions that count every number below a floor as executed and keep floors in snapshots, and reads at a follower that asks the leader for a read index (`ReadIndex`, `ReadIndexReply`) and answers once it has applied it; 13 more unit tests, 7 more parity tests | `pipeline 1`, `pipeline 4`, `readers read-index`, `readers follower`, `readers follower regions=abbaa far=8` |
| R12 | Session expiry (v1.12, ADR-0023): clients that register (`RegisterClient`, `RegisterReply`) and keep alive, requests that carry their session, entries stamped with their leader's time when sessions can expire, servers that expire sessions idle longer than `expiry=T` before applying an entry and answer requests in an unknown session as expired, registered sessions kept in snapshots, the monitor's session checks, and clients that stop or register again after an expiry; 10 more unit tests, 4 more parity tests | `sessions stop`, `sessions reregister` |
| R13 | Lease reads with clocks that drift (v1.13, ADR-0024, with ADR-0029's `clock=followers`): with `lease=B` every broadcast is a probe round started at the leader's own reading, echoes from a majority extend the lease to that round's start plus the election timeout over the bound, a leader answers `LEASE` reads at once while its lease runs (`lease=true` on the reply and the client's note) and with a round otherwise, and gives its lease up when it starts a transfer; 6 more unit tests, 5 more parity tests | `drift lease 100`, `drift lease 1000`, `drift lease 1000 drift=300`, `drift lease 4000 clock=followers` |
| R14 | One probe round for many reads (v1.16, ADR-0027): with `batchreads=on`, reads that reach a leader while a probe round is outstanding wait for the next round, which starts once every read of the outstanding round is confirmed; a leader that steps down refuses them; 2 more unit tests, 2 more parity tests | `readers read-index batchreads=on`, `readers follower batchreads=on` |
| R15 | FIFO client order (v1.17, ADR-0028): with `fifo=on` an exactly-once client's write names, in `after`, its previous write while that has no success; a leader holds a write whose predecessor it does not have (`RequestHeld`), appends the held chain once the predecessor arrives, and refuses held writes when it steps down or starts a transfer; a client that registers again resends in issue order and ignores old-session successes; the monitor checks that a write runs only after the one it names; 6 more unit tests, 2 more parity tests | `pipeline 4 fifo=on`, `pipeline 4 fifo=on seed=1 jitter=2` |
| R16 | Sessions, continued (v1.19, ADR-0030): with `retried=on` a client retries its registration and keep-alives with their numbers, like an exactly-once write (a `keepalive-retry` timer, a refusal sending them at once to the hint, a late success making its leader the guess); a registration copy is a duplicate while its session is open and counts as activity there; `maxsessions=N` bounds the open sessions, evicting the least recently used after time expiry (`SessionExpired` with `evicted=true`); servers track their peak of open sessions; the monitor checks evictions; the sessions summary adds `retried=on`, `maxsessions=N`, and `copies`, `evicted`, `peak`, `lost`; 15 more unit tests, 1 more parity test | `sessions reregister retried=on maxsessions=4 expiry=0` |
| R17 | Catching up ahead and joint consensus (v1.21, ADR-0032): a leader catches a spare up ahead of any change (`CatchUp`, `CatchUpStarted`, `CatchUpRejected`), with no deadline, until it is added or the leadership ends; a change catches up every server it adds and waits on the slowest; `JointChange` moves through C_old,new, whose decisions need both majorities, to C_new, which the leader appends once C_old,new commits, also for an inherited one; nothing else starts during the joint phase; the membership demo runs `add-ahead`, `replace`, and `replace-joint`, with `ahead=` and `stopped=` in its summary; 15 more unit tests, 3 more parity tests | `membership add-ahead`, `membership replace`, `membership replace-joint` |
| R18 | Transfers to an automatic target (v1.22, ADR-0033): `AutoTransfer` has a leader choose, once, the member it heard from within the minimum election timeout (an AppendReply of its term, a refusal included; a member not heard from counts from the election) with the highest match index, ties going to the first after it in server order; learners are never chosen; refusals are `AutoTransferRejected` with `NOT_LEADER`, `BUSY`, or `NO_TARGET`; the chosen target then runs as a named transfer; the handover demo runs `auto`, `down-target`, and `down-auto`, with `down=` in its summary, and a refused request ends the wait for the crash; 9 more unit tests, 2 more parity tests | `handover auto`, `handover down-auto` |
| R19 | Message sizes and chunked snapshots (v1.23, ADR-0034): `InstallSnapshot` carries an `offset` and `done`, a chunk holding C records of the snapshot under its header (`chunk=C`); a follower appends a chunk of the same snapshot only right after the records it holds, a first chunk of another snapshot replaces them, the last installs, and a crash loses the part; `SnapshotReply` answers an incomplete chunk with the records held, counts as hearing, and sends the next chunk at once; a learner's records are progress for a change; `anchor=on` sends a peer one reply behind entries anchored at the snapshot instead; `catch-up wide=on` gives each write its own key, and the summary adds `records-sent`, `snapshot-records`, and `catch-up-ticks` with any of these options or `bandwidth=B`; 20 more unit tests, 2 more parity tests | `catch-up wide=on snapshot=8 chunk=4 bandwidth=2`, `catch-up snapshot=4 anchor=on` |
| R20 | Serializable reads (v1.24, ADR-0035; its regions already ran): any server answers a `SERIALIZABLE` query at once from its own applied state, in any role, with its last applied index and its hint (a transfer's target while it transfers); a client reads serializably at a home server and retries at the next; the readers demo runs `serializable`, whose stale reads are measured, not violations; 8 more unit tests, 1 more parity test | `readers serializable` |
| R21 | Reads that follow what a client has seen (v1.25, ADR-0036): with `seen=on` a client keeps the highest index any answer named and sends it with every query, write, and keep-alive (`seen=N`, printed only when present); a server holds a `SERIALIZABLE` query until it has applied that far, and a leader serves a `LOCAL` or leased query below it by ReadIndex (`QueryHeld`); a success of a request that carried it names its entry's index (`index=N`); the monitor reports a tracked read below its client's acknowledged own write or below an answer it had heard; the `read-back` demo; 19 more unit tests, 3 more parity tests | `read-back serializable seen=on regions=abbaa far=8` |
| R22 | Disk faults (v1.27, ADR-0038): with `disk=TICKS` every change to a server's term and vote, log, truncations, and snapshots is also a write to its disk, durable at the sync the first write since the last one starts; a crash loses the unsynced writes (`torn=on` keeps a prefix drawn from the server's disk stream) and recovery starts from what the disk held (`DiskRestored`); persisting first, a server holds what it sends until its sync, a leader counts itself only for synced entries, and a lone candidate's own vote counts only once synced; with `persist=later` it answers at once and halts (`Halted`) at the two checks lost writes can reach; the monitor checks a restored server from its disk's term and vote; the `power-loss` demo; 29 more unit tests, 5 more parity tests | `power-loss writes`, `power-loss writes persist=later`, `power-loss election persist=later seed=1` |
| R23 | The experiment runner (v1.0, with v1.3's time series, v1.4's and v1.6's cluster lines, and every later plan feature, ADR-0011, ADR-0014, ADR-0015, ADR-0017): plans parsed and checked with Java's messages, the scenario catalog of every demo and configuration (504 names), the 69 run metrics in 18 groups, cluster shapes, the timeline with v1.14's `series confirmed`, v1.20's `series committing`, and ADR-0038's rule for two leaders after lost writes, summaries with Java's `%.2f` rounding, and the `experiment` and `timeline` commands; a plan naming a lab script is refused as unported; 15 more unit tests, 2 more parity tests | the twenty non-script `experiment`/`timeline` fixtures |
| R24 | The laboratory's lab scripts and headless session (v0.5, ADR-0010, with v1.15's membership controls and every later header field): `chronos-lab/1` scripts parsed and formatted with Java's line numbers, order of checks, and messages, including Java's `split`, `lines`, and `strip` semantics; the headless session that replays a script with Java's runtime refusals; the `script` command; and plans that name lab scripts (`scenario script:FILE`, resolved beside the plan, with Java's refusals on other cluster shapes) under `experiment` and `timeline`; 16 more unit tests, 2 more parity tests | the four `script` fixtures and the four fixtures of plans with lab scripts |
| R25 | The laboratory's read model (cluster, node, client, entry, and message views, ADR-0010), the time axis (ADR-0037) with its spans, cuts, and marks, the session's `follow` and rewind, the window controller's time-axis controls without Swing (go to a tick, step along the run kept ahead, rewind, reset, open a recorded run), and the `axis` and `axis-check PLAN` commands; `axis-check PLAN DIR`, which writes Java's JAR provenance, is refused as unported; 16 more unit tests, 2 more parity tests | the four `axis` fixtures and the `axis-check` fixture |
| R26 | Deterministic charts and scientific provenance (ADR-0042): SHA-256 (`digest`), a versioned source manifest and build provenance embedded by `build.rs` (`provenance`), a standard-library chart engine with Java's bar and line semantics, a 5×9 bitmap font drawn for Chronos, and a stored-DEFLATE PNG writer (`chart`), and `chronos-evidence/1` manifests written transactionally and checked by `verify-evidence` (`evidence`); `report PLAN DIR` and `axis-check PLAN DIR` write Java's tables below a first line naming the Rust build; new commands `charts PLAN TABLES DIR`, `verify-evidence PATH [release]`, `provenance [sources \| check DIR]`; 50 more unit tests, 1 more parity test | the committed `exp-0002` and `exp-0017` tables, the `axis-check` fixture table; all 47 committed datasets in the [parity report](../docs/06-experiments/rust-parity-report.md) |
| R27 | Run files (ADR-0039, ADR-0043): `chronos-run/1` read and written line for line as Java's `RunFile`, with its refusals, line numbers, re-formatting check, and replay budget; `ClusterSetup` and `RaftCluster::of`; `record SCRIPT FILE.run` and `record PLAN DIR [scenario=NAME] [seed=N] [trace=full\|digest]`, `replay FILE.run\|DIR` (exit 0, 1 for a mismatch, 2 for a refused file), `replay-check PLAN [DIR]` (EXP-0043's measures, with a manifest when written); Rust writes `java=rust-RELEASE` in the provenance line, and each build replays the other's files; 21 more unit tests, 2 more parity tests | the four `replay` fixtures Java's `verify` checks; every committed plan's `replay-check` summary |
| R28 | The laboratory without Swing (ADR-0044): Java's `LabController` whole (selection, every check and control, Save run); `render FILE PNG`, the window painted by the port's own `picture` module at Java's sizes, colors, and texts, with a golden SHA-256; `lab`, a terminal laboratory of typed commands with Java's options, refusals, `FILE.run`, and `out=FILE`, which needs no display (Java's refuses headless); the font's `·` glyph; 23 more unit tests, 3 more parity tests | `render` lines for the 29 committed scripts; 400 seeded controller sequences against Java's `LabController` |

## Reports, charts, and evidence (R26)

From the repository root, with the binary built:

```sh
rust/target/release/chronos report docs/06-experiments/data/exp-0017.plan build/r   # tables, charts, manifest
rust/target/release/chronos verify-evidence build/r                                 # 0 verified, 1 failed, 2 refused
rust/target/release/chronos verify-evidence build/r release                         # also: a clean, known build
rust/target/release/chronos charts docs/06-experiments/data/exp-0017.plan build/r build/c   # charts from tables, no runs
rust/target/release/chronos provenance                                              # what this binary was built from
rust/target/release/chronos provenance check rust                                   # does this tree match it?
java rust/tests/jdk/PngCheck.java build/r/*.png                                     # the JDK decodes the PNGs
```

The tables equal Java's below their first line; the charts show Java's data but are drawn by Rust's own engine and
font, so their bytes are Rust's ([ADR-0042](../docs/05-decisions/0042-rust-charts-and-provenance.md)). A manifest's
`execution` section is self-reported; release evidence binds the executable's digest outside the program, and
nothing here signs anything.

## Run files (R27)

```sh
rust/target/release/chronos record src/test/fixtures/lab-session.script build/a.run      # a script's run, with its trace
rust/target/release/chronos record docs/06-experiments/data/exp-0011.plan build/runs      # a plan's runs, digests alone
rust/target/release/chronos replay build/runs                                           # 0 all match, 1 a mismatch, 2 refused
java -jar build/chronos.jar replay build/runs                                           # Java replays Rust's files too
rust/target/release/chronos replay-check docs/06-experiments/data/exp-0011.plan build/rc # EXP-0043's tables and a manifest
```

A file Rust writes differs from Java's for the same run only in its provenance line, which names the Rust build
(`java=rust-RELEASE`), and its final SHA-256 ([ADR-0043](../docs/05-decisions/0043-rust-run-files.md)). The SHA-256
detects a changed file; it signs nothing.

## Scenario files and JSON reports (IntelligenceOS I2)

```sh
rust/target/release/chronos scenario rust/scenarios/prevote-lossy.json build/s     # 0: every invariant held
rust/target/release/chronos scenario rust/scenarios/power-later-torn.json build/s  # 1: one was violated, by design
rust/target/release/chronos verify-evidence build/s                                  # checks all three files per run
rust/target/release/chronos replay build/s/prevote-lossy.run                         # the run file replays
```

A `chronos-scenario/1` file names one run in JSON: a catalog scenario or `script:FILE`, a seed, conditions, and
optionally a plan's cluster line ([ADR-0046](../docs/05-decisions/0046-scenario-interface-and-reports.md)). Each run
writes its `chronos-run/1` file, its trace as `chronos-trace-json/1` lines (each with its exact `chronos-trace/4`
line), a `chronos-invariants/1` report with 19 invariant families (`pass`, `fail`, or `not_exercised`, Java's
messages classified, never reworded), and a `chronos-evidence/1` manifest. Every output is a simulated result about
one seeded run of the educational Raft: evidence, not proof, and not a measurement. This command is Rust's own; Java
has none.

## The CodeProof log model (ADR-0069)

```sh
rust/target/release/chronos scenario rust/scenarios/codeproof/t4-two-takeovers.json build/l   # 1: two lock holders
rust/target/release/chronos scenario rust/scenarios/codeproof/control-two-appends.json build/l # 0: no check fails
```

A scenario file with `"model": "codeproof-log-1.0.0-rc.5"` runs a model of CodeProof's transparency log, its lock file and
one to three writers, as read from its source at `17f3220` (`src/codeproof/`). A tick is one operation on a file. The
workload is `append`, `gate` and `verify`; the faults are `kill`, `pause` and `clock`, and a kill or pause names its step. It is a
simulated result, not CodeProof's code ([EXP-0074](../docs/06-experiments/EXP-0074-codeproof-log-model.md)). `explore` can place
`kill`, `pause` and `clock` events in it ([EXP-0075](../docs/06-experiments/EXP-0075-codeproof-log-predictions.md)).

## The Sandbox authority model (ADR-0070)

```sh
rust/target/release/chronos scenario rust/scenarios/sandbox/t1-revocation-not-stored.json build/s  # 1: success after a revoked row
rust/target/release/chronos scenario rust/scenarios/sandbox/control-revoked.json build/s           # 0: no check fails
```

A scenario file with `"model": "sandbox-authority-b5bd38c"` runs a model of Sandbox's audit log, record files and leases on one or
two hosts, as read from its source at `b5bd38c` (`src/sandbox/`). A tick is one step. The workload is `start`, `revoke`, `renew`, `ask`, `grant`
and `policy`; the faults are `kill`, `pause`, `slow`, `log-down`, `records-down`, `lose-answer` and `clock`. `without` switches off repairs that
Sandbox has, to show the races they closed. It is a simulated result, not Sandbox's code
([EXP-0079](../docs/06-experiments/EXP-0079-sandbox-authority-model.md)). `"model": "sandbox-authority-5b294e4"` is Sandbox's repair of what that
model and the trials found, with two more steps, `decide` and `offer-lease`, and seven repairs that `without` can switch off
([EXP-0080](../docs/06-experiments/EXP-0080-sandbox-repair-linux.md)). `"model": "sandbox-authority-4ede5de"` is Sandbox's merged
`main`, where an attempt that is over is over at once: six more repairs, the steps `read-program` and `register`, `mcp` in a `start` (an MCP server
works for the attempt, for so long), `mcp_start` (how long it takes to start) and the fault `caller-dies`, which only this model takes. Its
`t19-`, `t20-` and `t21-` files fail, as the real program does
([EXP-0085](../docs/06-experiments/EXP-0085-sandbox-merged-model.md)). `"model": "sandbox-authority-169912a"` is Sandbox's repair of those
three: a revocation counts from its row on, only for as long as it lasts, and waits for no file. It has the step
`tell-fence`, eight more repairs and two more checks, and the files `row-*`
([EXP-0087](../docs/06-experiments/EXP-0087-sandbox-row-on-model.md)). `"model": "sandbox-authority-5cf2305"` is Sandbox's `main` after that: what runs
is told of a revocation once, right after its row. It has the steps `watch` and `tell-revoked`, one more repair, `told-once`, one more check, and the files `once-*`
([EXP-0092](../docs/06-experiments/EXP-0092-sandbox-once-model.md)). `predict FILE DIR model=NAME` runs a file under another model.

## The NeuralSurgeon run record model (ADR-0073)

```sh
rust/target/release/chronos scenario rust/scenarios/neuralsurgeon/t1-cosine.json build/n              # 1: resumed with the old rate
rust/target/release/chronos scenario rust/scenarios/neuralsurgeon/control-two-names.json build/n      # 0: no check fails
rust/target/release/chronos predict rust/scenarios/neuralsurgeon/t1-cosine.json build/n runs=1 model=neuralsurgeon-run-de4f368
```

A scenario file with `"model": "neuralsurgeon-run-6f4e202"` runs a model of NeuralSurgeon's run directory, snapshots and adapter
registry on one disk, as read from its source at `6f4e202` (`src/neuralsurgeon/`). `neuralsurgeon-run-de4f368` is its `main` after the
first repairs, and `neuralsurgeon-run-1c74c4f` after the later ones: a missing scheduler step is made at the resume, and findings are about the whole run
([EXP-0099](../docs/06-experiments/EXP-0099-neuralsurgeon-settled-model.md)). `neuralsurgeon-run-afa2700` is the one after that: a run keeps its heartbeat until it has ended
([EXP-0102](../docs/06-experiments/EXP-0102-neuralsurgeon-kept-model.md)). A tick is one step of a thread. The workload is `train` and `resume`, which may end early in six ways, `analyze`, `hash`, `register` and `judge` (what IntelligenceOS makes of the
run); the faults are `kill`, `pause` and `full`, a disk without room, and each names its step. The mathematics of training is not modelled: two trainings are
the same if the same went into them. It is a simulated result, not NeuralSurgeon's code
([EXP-0096](../docs/06-experiments/EXP-0096-neuralsurgeon-run-record-model.md)). A harness in NeuralSurgeon runs the real program in the same scenarios
([EXP-0100](../docs/06-experiments/EXP-0100-neuralsurgeon-harness.md)).

## The Constellation executor model (ADR-0075)

```sh
rust/target/release/chronos scenario rust/scenarios/constellation/t3-free-fails.json build/c     # 1: a failed free that nobody is told
rust/target/release/chronos scenario rust/scenarios/constellation/no-fault.json build/c          # 0: no check fails
rust/target/release/chronos predict rust/scenarios/constellation/t3-free-fails.json build/c runs=1 model=constellation-exec-f38e3d1
```

A scenario file with `"model": "constellation-exec-0a79ab6"` runs a model of Constellation's executor, the part that sends each operation to
a device and plans again when one fails, as read from its source at `0a79ab6` (`crates/constellation-core/`), and of the files that its task
program writes. `constellation-exec-f38e3d1` is the same after the repair of T1 to T6. A step is one call to a device or one write of a file.
The workload is `run`, `restore` and `task`. The faults are `out-of-memory`, `device-error` and `hang` at a named call to a named device, and `full` and `kill` for a task.

- **`on` names the devices of an operation:** the first is where it is planned, the others are for the plans after a fault. Without it the order is `d0`, `d1` and so on, and a short list is completed in that order.
- **If two faults name the same call, the first in the file strikes.**
- **There is no arithmetic, no cost and no time.** A tensor's value is a list of what it was made from, and the placement is given.

It is a simulated result, not Constellation's code ([EXP-0108](../docs/06-experiments/EXP-0108-constellation-executor-model.md)).

## The IntelligenceOS control plane model (ADR-0076)

```sh
rust/target/release/chronos scenario rust/scenarios/intelos/evaluation-during-a-deploy.json build/c     # 1: a deployment after a failed evaluation
rust/target/release/chronos scenario rust/scenarios/intelos/quiet.json build/c                          # 0: no check fails
rust/target/release/chronos predict rust/scenarios/intelos/evaluation-during-a-deploy.json build/c runs=1 model=intelos-control-f9a021b
```

A scenario file with `"model": "intelos-control-209ae9f"` runs a model of how IntelligenceOS decides from its ledger, as read from its source at
`209ae9f`: one ledger, the commands that people start, one control API and one gateway. `intelos-control-f9a021b` is the same after the repair of
T1 to T10. With `+m2` at the end of a name, records get their time as the source has it. With `+m3`, requests to the control API also keep their order, and an unreadable ledger and a failed training matter as in the source. With `+m4`, the control API takes the next request before the answer to the last change is out, as in the source: use these for new work. A tick is one step of a program, such as one read or one append, and no length of time.
The workload is `approve`, `evaluate`, `train`, `read` (a CodeProof report), `envelope`, `deploy`, `rollback`, `promote`, `gate`, `serve` and `ask`, and
`edit`, `data` and `project`, which change a file. The faults are `kill` and `pause` before a named step of a command, `unreadable` and `unwritable` for the ledger, and `clock`.

- **Results of evaluations are given,** not measured. So is whether a promotion is better.
- **`saw` in a rollback** is the number of the command whose deployment its operator has seen. With `names` they say so (`--undo`), which `209ae9f` cannot do.
- **An envelope bound to a `commit`** is bound to the first commit of the project that is its subject.
- **Prices are left out,** so which of two equal models `auto` takes means nothing.

It is a simulated result, not IntelligenceOS's code ([EXP-0114](../docs/06-experiments/EXP-0114-intelligenceos-control-model.md)).

## The ComputeMesh 1.2.1 model (IntelligenceOS I3)

```sh
rust/target/release/chronos scenario rust/scenarios/computemesh-partition.json build/m     # 0: invariants held
rust/target/release/chronos scenario rust/scenarios/computemesh-worker-crash.json build/m  # 0, H4 fails (orphans)
rust/target/release/chronos verify-evidence build/m
cd rust && cargo test --release --lib exp_0044_sweep -- --ignored --nocapture        # EXP-0044's table
```

A scenario file with `"model": "computemesh-1.2.1"` runs a model of ComputeMesh 1.2.1's coordinator, scheduler,
storage, and workers, as read from its source at `4108eea`
([ADR-0047](../docs/05-decisions/0047-computemesh-model.md), `src/computemesh/`). It takes a `cluster` object, a
`horizon`, a `workload`, and `faults` (crash, power loss, recover, partition, heal). Its report holds 11 invariants,
which decide the exit status, and 4 hypotheses H1–H4, which are reported but do not change it, with measurements
such as reruns and overlapping runs. It writes no run file. A ComputeMesh run is a simulated result about a model:
it is not ComputeMesh's code, and nothing in it was measured on hardware
([EXP-0044](../docs/06-experiments/EXP-0044-computemesh-model.md)).

One model runs every ComputeMesh version, `computemesh-1.2.1` and `computemesh-1.3.0-rc.3` (and `+m2`), `-rc.4`,
`-rc.5`, `-rc.6`, `-rc.7`, `-rc.9` (and `+m2`), and `computemesh-1.3.0` (and `+m2`, `+m3`). `src/computemesh/version.rs` holds the names and the table of rules that differ
([ADR-0063](../docs/05-decisions/0063-one-computemesh-services-model.md)). `tests/baseline.rs` checks that 718 recorded
outputs stay the same; a row that fails is never re-recorded
([EXP-0066](../docs/06-experiments/EXP-0066-one-model-same-outputs.md)), and `tests/model_pairs.rs` that rc.3 and rc.4
differ only in what `restarts` counts. From rc.4 on, a scenario may run services
with `{"at":T,"service":{"replicas":R}}`, `{"at":T,"exit":{"job":J,"slot":S}}` and the cluster key
`start_fails_until`, and `restarts` is judged by the version's documented contract. `computemesh-1.3.0-rc.9+m2`
accepts these and rc.3's spellings below, and reports the service checks s1 to s6 as well
([ADR-0064](../docs/05-decisions/0064-computemesh-rc9-service-checks.md)). `predict model=` reads the file again under
the named version. `tests/rc9_m2_predictions.rs` checks that its 22 committed predictions stay the same
([EXP-0067](../docs/06-experiments/EXP-0067-computemesh-rc9-m2-predictions.md)).
`computemesh-1.3.0` is the released revision, with rc.9+m2's rules. It alone takes the faults `commit-hold` and
`commit-release`, between which the coordinator's disk is held: a commit waits 5 s, each batch is tried once more
alone for 5 s, and then it fails
([ADR-0065](../docs/05-decisions/0065-computemesh-1.3.0-service-campaign.md)). `tests/v1_3_0_predictions.rs` checks its
23 committed predictions ([EXP-0068](../docs/06-experiments/EXP-0068-computemesh-1.3.0-predictions.md)).

Every check has a negative control: a short hand-written trace that makes it fail (`src/computemesh/control_tests.rs`,
`src/consensus/tests/controls.rs`). A test fails if a check, or a second place that reports it, has none. `i7` missed a
cancelled job that is assigned again after a coordinator restart; `computemesh-1.3.0+m2` corrects that and is otherwise
`computemesh-1.3.0` ([ADR-0067](../docs/05-decisions/0067-i7-across-restarts.md),
[EXP-0070](../docs/06-experiments/EXP-0070-negative-controls.md)). `s5` failed a replica that ends in the tick it starts;
`computemesh-1.3.0+m3` corrects that too ([ADR-0068](../docs/05-decisions/0068-s5-counts-the-first-report.md)).

`src/target/` is the one interface to both models ([ADR-0066](../docs/05-decisions/0066-shared-reliability-infrastructure.md),
P2): names, pinned sources, the scenario reader, one run, and the reductions `minimize` tries. A new model is one more
file there and one more entry in `ALL`.

Under `"model": "computemesh-1.3.0-rc.3"` a scenario may also run services (ADR-0053 E4,
[EXP-0056](../docs/06-experiments/EXP-0056-computemesh-1.3-services-model.md)). The workload entry is
`{"at":T,"service":{"replicas":R,"max_backoff":S,"health":{"interval":S,"threshold":N,"start_period":S},"run_ticks":N}}`,
with the times in seconds and `run_ticks` in ticks. The faults are `replica-exit`, `health-fail` and `health-pass`, each
with a `job` and a `slot`. A run with a service adds six invariants and one hypothesis to its report:

- s1–s6: replicas stay up, restart backoff, endpoints, fenced reports, health kills, a stopped service;
- s8: the restart count, a hypothesis.

It also adds the measurements `replica_restarts`, `reported_restarts` and `health_kills`, among others. A run without
a service reports exactly what it did before E4.

## CodeProof acceptance reports and regression contracts (IntelligenceOS I4)

```sh
rust/target/release/chronos accept build/m build/acc                       # one CodeProof report per bundle, unsealed
rust/target/release/chronos contract build/m/computemesh-worker-crash-scenario-evidence.json build/k expect=detected
rust/target/release/chronos contract-check build/k build/k-run             # 0 met, 1 not met, 2 refused
```

`expect=exercised checks=ID,...` ([ADR-0054](../docs/05-decisions/0054-computemesh-rc3-model-revision-2.md)) saves a
contract on checks that were exercised and held: it is met while each still has observations and holds. It guards a
fix whose old fault was a check that never ran, where there is no counterexample to keep.

`accept` reads verified `scenario` bundles and writes CodeProof acceptance reports, schema `1.0.0`
([ADR-0048](../docs/05-decisions/0048-codeproof-acceptance-reports.md), `src/acceptance/`). Every check is
`observed`; nothing is sealed, signed, or `formal`, so CodeProof grades the reports `unverified`. `at=TIME` fixes
`generated_at` and makes the bytes reproducible. `contract` saves a counterexample as a scenario, a
`chronos-contract/1` record, and a CodeProof policy; `contract-check` reruns it and writes a contract report that the
policy gates on, with `codeproof gate --policy DIR/codeproof.policy.toml --report OUT/NAME-contract-acceptance.json`.
CodeProof is not a dependency: [EXP-0045](../docs/06-experiments/EXP-0045-codeproof-acceptance.md) ran it from a
separate local build.

## Fault exploration and minimization (IntelligenceOS I5)

```sh
rust/target/release/chronos explore rust/benchmarks/computemesh-worker-crash.json build/x   # every point of a space
rust/target/release/chronos minimize build/x/computemesh-worker-crash-r11.json build/m      # a smaller failure, same seed
rust/target/release/chronos contract build/m/computemesh-worker-crash-r11-min-scenario-evidence.json build/k expect=detected
```

A `chronos-space/1` file names a base scenario, axes of explicit values at dotted paths, a seed range, and a target
(`invariants`, `hypotheses`, or `check:ID`) ([ADR-0049](../docs/05-decisions/0049-fault-exploration-and-minimization.md),
`src/exploration/`). `explore` checks every run before it runs any, then writes `NAME-runs.csv`, `NAME-cells.csv`, the
first `keep` found runs of each cell as scenario files, and a bundle that `verify-evidence` checks; it exits 0 whatever it
finds. `minimize` shrinks a scenario with fixed passes and a budget of 2,000 runs while its target check still fails,
and never changes the seed. The fault benchmark suite is `benchmarks/`, with results in `benchmarks/results/` that a test
reproduces ([EXP-0046](../docs/06-experiments/EXP-0046-fault-benchmarks.md)). Its shares are simulated results about
the models over finite seeds, not measurements and not proofs.

`minimize ... passes=2` ([EXP-0071](../docs/06-experiments/EXP-0071-minimize-by-component.md)) removes everything on one
component of ComputeMesh, then groups such as a held disk with its release, then single events. It also makes services
smaller, and it never makes a hold, an outage or a partition longer. Raft has only `passes=1`, the default.

A `chronos-space/2` file ([EXP-0072](../docs/06-experiments/EXP-0072-generated-schedules.md)) also generates its
schedules: it names kinds of event, ticks, and at most how many together. `explore` then writes two more tables. One
counts what was covered, and one lists each combination skipped as invalid, with the reason. Coverage is not correctness.

`corpus-check FILE|DIR` checks the regression corpus in [`corpus/`](corpus/), one `chronos-corpus/1` or `/2` file per
confirmed finding ([ADR-0066](../docs/05-decisions/0066-shared-reliability-infrastructure.md) P5):

```sh
rust/target/release/chronos corpus-check rust/corpus      # 0 as recorded, 1 not, 2 refused
```

It checks the digests of the files an entry names. Then it runs the scenario on the version with the defect, which must
fail, and on the fixed one, which must pass. A finding without a fix has only the first run. It
tests Chronos's models, not the systems they describe.

`campaign FILE OBSERVATIONS DIR` compares every real run of a campaign with its predictions at once (ADR-0066 P6). The
file, `chronos-campaign/1`, `/2` or `/3`, states the target's revision, the binaries, the scenarios, the predictions, and how many
runs there must be ([`campaigns/`](campaigns/)). `codeproof-1.0.0-rc.5-log.json` was written before its runs,
which EXP-0077 holds (ADR-0069). In version 2 of both formats a commit's name may also have 64 digits.
A new campaign uses version 3: everything that a prediction names has to be seen, or the file says before the runs that
nobody can see it ([ADR-0074](../docs/05-decisions/0074-commit-names-of-64-digits.md)):

```sh
rust/target/release/chronos campaign rust/campaigns/computemesh-1.3.0-services.json \
    docs/06-experiments/data/exp-0069 build/campaign        # 0 agrees, 1 differs or incomplete, 2 refused
```

A run that is missing, extra, inconclusive, or of another binary, revision, harness or scenario is listed, and the
campaign is `incomplete`. No status accepts a release, and `envelope` takes no campaign
([EXP-0073](../docs/06-experiments/EXP-0073-campaign-file.md)).

## IntelligenceOS evidence envelopes (IntelligenceOS I6)

```sh
rust/target/release/chronos envelope build/m build/env                  # one envelope per verified bundle
rust/target/release/chronos envelope build/m build/env bind=.           # with git and file bindings (clean builds only)
intelos ingest envelope build/env/NAME-scenario-envelope.json            # run by an operator, in their workspace
```

`envelope` writes IntelligenceOS evidence envelopes v1 from verified `scenario`, `explore`, and `minimize` bundles
([ADR-0050](../docs/05-decisions/0050-reliability-studio-and-envelopes.md), `src/envelope/`): source `chronos`, subject
`simulation:MODEL/NAME`. A failed invariant is `fail`; a `pass` needs an exercised invariant and a build from a clean
tree, otherwise `inconclusive`; explorations and minimizations are `info`. The bytes are deterministic, so ingesting
twice records once. [EXP-0047](../docs/06-experiments/EXP-0047-intelligenceos-envelopes.md) ingested them with a
local build of `intelos`. The views that would draw them are specified in
[RELIABILITY_STUDIO_SPEC.md](../RELIABILITY_STUDIO_SPEC.md).

## Differential verification against ComputeMesh (D1, D2)

```sh
rust/target/release/chronos predict rust/differential/worker-kill.json build/p runs=20   # what the model allows
rust/target/release/chronos compare build/p/worker-kill-prediction.json OBSERVATION.json build/c   # one verdict per property
```

`model=NAME` reads the scenario under another revision of its model with the same source, such as
`computemesh-1.3.0-rc.3+m2` for an rc.3 file ([ADR-0054](../docs/05-decisions/0054-computemesh-rc3-model-revision-2.md)):
the prediction keeps the file and its SHA-256, so the real runs that realized it still compare.
`sweep=FILE` widens the sweep by a reviewed `chronos-sweep/1` file, which moves one fault of the scenario by offsets of
at most one tick ([ADR-0055](../docs/05-decisions/0055-computemesh-cancel-kill-sweep.md)). The prediction is then named
`<name>-swept`, records the sweep file, its decision and reason, and keeps each offset's counts; the scenario file and
its SHA-256 stay as they are.

`predict` sweeps a ComputeMesh scenario over `runs` seeds and writes a `chronos-prediction/1` file
([ADR-0052](../docs/05-decisions/0052-computemesh-real-system-differential.md), `src/differential/`). The file holds:

- every final outcome and how many runs ended in it;
- each check's counts and whether it `holds`, `fails`, `varies`, or was `not_exercised`;
- each measurement's range.

`compare` reads `chronos-observation/1` files that a harness outside Chronos wrote from real runs. It refuses another
ComputeMesh revision or another scenario, and it gives each property of each run one verdict: `agree`, `reproduced`,
`discrepancy`, `not_observable`, or `not_exercised`. It exits 1 when there is a discrepancy and 2 for a refused file.

`observation-check FILE` reads an observation as `compare` would, without a prediction, and exits 2 if it is refused. A
harness can test its output with it. `system.name` must be a real system this build has a model of.

`chronos-observation/2` (ADR-0053 E3) adds each run's `exit_codes`, compared as an `exit-code` property derived from
the predicted outcomes, and `harness_only` properties, which get `not_modelled`; a comparison with a `/2` file writes
`chronos-differential/2`, and one of `/1` files alone stays `/1`. `verify-evidence` checks the bundles of either version (E5).

Chronos starts no process and opens no socket.

- **The real harness (D2)** is `tests/differential/` in ComputeMesh's tree. It is proposed as the draft pull request
  Marioiubas/computemesh#16, and it writes the observation files.
- **Its first run** is in [EXP-0048](../docs/06-experiments/EXP-0048-computemesh-differential-smoke.md), with the data
  in `docs/06-experiments/data/exp-0048/`.
- **The three `worker-kill-fixture-*.json` files** in `differential/` are hand-written fixtures. They are labelled as
  such and are about nothing real.

## Render and the terminal laboratory (R28)

```sh
rust/target/release/chronos render src/test/fixtures/lab-session.script build/lab.png   # the window as a PNG
rust/target/release/chronos lab clients=2 out=build/mine.run                            # type help for the commands
printf 'step 40\nselect n2\ncrash\nstate\n' | rust/target/release/chronos lab     # or through a pipe
rust/target/release/chronos lab build/mine.run                                           # a saved run, at tick 0
```

The picture has Java's layout and data in Rust's own pixels
([ADR-0044](../docs/05-decisions/0044-rust-render-and-terminal-lab.md)). The terminal laboratory takes Java's options
and gives Java's messages; each command is one of the window's buttons or clicks (`select n2`, `crash`, `goto 45`,
`transfer auto`, `save`, `png FILE.png`). Unlike Java's window it needs no display, and it has no Play timer.
