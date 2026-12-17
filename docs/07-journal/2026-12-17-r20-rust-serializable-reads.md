---
title: "2026-12-17 — R20: serializable reads in Rust"
type: journal
status: verified
created: 2026-12-17
updated: 2026-12-17
tags: [chronos]
---

# 2026-12-17 — R20: serializable reads in Rust

## Intent

R20 continues the R series the owner authorized without asking before each
milestone ([ADR-0041](../05-decisions/0041-rust-port.md)). It ports
serializable reads, the second half of v1.24
([ADR-0035](../05-decisions/0035-servers-in-regions.md)):
`readers serializable`, where each reader's home server answers at once from
its own state, whatever its role, possibly stale. The first half of v1.24,
servers in regions (`regions=LETTERS far=TICKS`), already ran in Rust.

The parity target is Java's golden trace `readers-serializable.trace`.

## Changes and rationale

- **Servers**, in `rust/src/consensus/node.rs`: a `SERIALIZABLE` query is
  answered at once from the server's own applied state, with its last applied
  index and its hint, in any role: a follower with or without a leader, a
  candidate, a new leader before its no-op commits, a leader transferring
  (whose hint is the target), a spare outside the membership, and a server
  removed by a committed configuration. It used to fail the run as a later
  milestone. Waiting for what a client has seen (ADR-0036) comes with R21.
- **Clients**, in `rust/src/consensus/client.rs`: `reading_at_in(server,
  mode)` gives a policy that reads at a home in `FOLLOWER` or `SERIALIZABLE`
  mode, as Java's `readingAt(server, reads)`; `reading_at(server)` stays the
  follower case. The client already sent home reads first to the home and
  retried at the next server.
- **The demo**, in `rust/src/app/readers.rs`: `serializable` is no longer
  refused; reader `r` reads at the same server as in follower mode.
- **The monitor** already treated serializable reads as not linearizable:
  stale ones are measured, not violations, and a wrong value is still one.
  Nothing changed there.

## Verification

Run on Rust 1.97.0 and Temurin 25.0.5.1, Linux:

- **The fixture:** `readers-serializable.trace` is identical on the first run,
  and the `readers follower` traces, with and without regions, still are.
- **`cargo test --release` in `rust/`:**
  - 358 unit tests, 8 of them new:
    - 6 in `rust/src/consensus/tests/serializable.rs`, from Java's
      `SerializableReadTest`, with the same schedules and expected lines:
      answers at once from the server's own state, also as a candidate; a new
      leader answering before its no-op commits; a transferring leader
      naming its target; a follower with no leader or halfway through a
      chunked snapshot; a spare and a removed server; the mode's properties
      and the policy's checks;
    - in `rust/src/consensus/client_tests.rs`, a client reading at its home
      and retrying at the next server;
    - in `rust/src/app/readers_tests.rs`, from Java's `RegionsScenarioTest`:
      36 serializable reads take 144 ticks at distances 2, 4, and 8 on seeds
      0 to 2, with no violation, and some are stale.
  - 62 parity tests. The new one is the fixture; the readers options test now
    uses `disk=4` as its example of a refused option.
  - Not ported as unit tests: Java's property over faults, and the monitor's
    fabricated traces (the Rust monitor's freshness check was ported with
    R7). The sweep covers the mode with faults and options.
- **A mutation probe:** answering with the known leader instead of the hint
  (which names a transfer's target) makes one test fail. With the code
  restored, it passes, and the sweep's binary was built after.
- **`cargo clippy --release --all-targets -- -D warnings`:** nothing reported.
- **`cargo fmt --check`:** clean.
- **Differential runs against the Java jar:** 810 lines, 2 intended
  mismatches; see [Sweep results](#sweep-results).
- **`java tools/Chronos.java verify`:** not re-run for this commit. Nothing
  under `src/` or `tools/` changed since it last passed.

### Sweep results

`diff20.sh`, on a binary pinned after a clean `cargo build --release`,
against `build/chronos.jar` (Temurin 25.0.5.1): **810 lines compared, 2
mismatches**. Each line compares stdout, stderr, and the exit code. The lines
cover:

- `readers serializable`, `readers follower`, and `readers read-index`, each
  with no option, `prevote=on`, `checkquorum=on`, both, `leasevote=on`,
  `snapshot=4`, `snapshot=4 chunk=2 anchor=on`, `batchreads=on`,
  `expiry=60`, `lease=1100 prevote=on`, and `bandwidth=2`;
- for each of those, seeds 0, 7, 42, and -5 with no faults, jitter 1 and
  loss 50, jitter 3 and loss 150, and jitter 10 and loss 500; `drift=300`
  with faults; `regions=abbaa` at `far=2`, 4, and 8, with and without
  faults; and `regions=aabbb far=6`;
- `readers serializable` on seeds 1 to 12 at loss 300;
- the refusals of `readers` with no mode, an unknown option, `lease` as a
  mode, and a seed that is not a number.

The two mismatches are intended: `readers serializable disk=4` and
`read-back serializable seen=on`. Java runs them, and Rust refuses them
(exit 2) until v1.27's and v1.25's milestones.

## Findings and limitations

- GitHub CI still cannot confirm this. Both jobs are refused before starting
  by the account's billing block (see the
  [R3 journal](2026-12-14-r3-rust-raft.md)).
- The finite differential runs are evidence, not proof of equivalence.
- Plans' `metrics places` and the laboratory's serializable clients come with
  the experiment runner and the laboratory.

## Student explain-back

Not assessed. The Rust port is not part of the defense material (ADR-0041).

## Next session

R21: reads that follow what a client has seen (v1.25,
[ADR-0036](../05-decisions/0036-reads-that-follow-what-a-client-has-seen.md),
`read-back`, `seen=on`).
