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
| R12 onward | The other options of v1.12 to v1.28 in the order they were built, starting with session expiry (v1.12, `sessions`); FIFO order (`fifo=on`, v1.17) and serializable reads (v1.24) come with their milestones; joint consensus and catching up ahead (`add-ahead`, `replace`, `replace-joint`) come with v1.21; chunks, the anchor, and a key per write (ADR-0034) come with v1.23; then the experiment, report, script, lab, record, and replay commands, with v1.3, v1.4, and v1.6's experiment features | next |
