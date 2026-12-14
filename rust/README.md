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
| R5 onward | The options of v1.1 to v1.28 in the order they were built, then the experiment, report, script, record, and replay commands | next: PreVote (v1.1) |
