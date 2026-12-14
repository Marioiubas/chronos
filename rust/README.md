# Chronos in Rust

A port of the Java project to Rust, in progress ([ADR-0041](../docs/05-decisions/0041-rust-port.md)).
The Java project in `src/` stays authoritative; this tree uses the Rust standard library only.

```sh
cd rust
cargo test --release        # unit tests and the parity list
cargo run --release -- ordering
```

`tests/parity.rs` runs the binary and compares its output, byte for byte, with the Java golden fixtures in
`../src/test/fixtures/`. A command not yet ported exits with status 2.

| Milestone | Ported | Parity |
|---|---|---|
| R1 | `core` (`SimTime`, `NodeId`), `simulation` (scheduler, `SplitMix64`), 25 unit tests | `ordering` |
| R2 | `network`, the `flood` demos | next |
