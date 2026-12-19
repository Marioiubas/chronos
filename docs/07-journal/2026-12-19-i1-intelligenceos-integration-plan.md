---
title: "2026-12-19 — I1: the IntelligenceOS integration plan"
type: journal
status: verified
created: 2026-12-19
updated: 2026-12-19
tags: [chronos]
---

# 2026-12-19 — I1: the IntelligenceOS integration plan

## Intent

The owner asked for the IntelligenceOS work to start "after the Rust
migration" ("finish the rust migration and then start on this prompt"), and
said "yes" to starting it after R28.

I1 does three things before anything is built:

- shows that the migration is finished, at one revision;
- reads the two partners Chronos integrates with first;
- writes down the boundaries.

The decision is
[ADR-0045](../05-decisions/0045-intelligenceos-reliability-engine.md).

## Changes and rationale

- **`CHRONOS_STARTUP_INTEGRATION.md`** (repository root) holds:
  - Chronos's role;
  - the four evidence classes;
  - the brief's layers mapped onto existing modules;
  - what ComputeMesh and CodeProof actually do, with citations;
  - the brief's scenarios set against ComputeMesh 1.2.1;
  - the plans for I2–I6;
  - specifications only for Constellation, the security work, and
    NeuralSurgeon;
  - questions for the owner.
- **ADR-0045** fixes the boundaries:
  - Java and the vault records unchanged;
  - one standard-library-only package;
  - evidence classes, with "production observation" never produced;
  - models of pinned revisions that never connect to the real systems;
  - CodeProof's own acceptance-report format, never sealed or signed by
    Chronos;
  - security scenarios only as specifications;
  - milestones I1–I6.
- **`rust/tests/jdk/ParitySweep.java`** runs every packaged-demo check of
  Java's `verify` through any executable. It reads the list from
  `tools/Chronos.java` at run time and compiles it with the JDK's compiler, so
  the list cannot drift from Java's.
- **The [parity verification report](../06-experiments/rust-parity-verification.md)**
  re-checks the whole port at `f3f89e2`.
- **[ComputeMesh 1.2.1: the coordination protocol](../02-architecture/computemesh-1.2.1-protocol.md)**
  is the source record for I3.

### Two findings that changed the plan

- **ComputeMesh leases never expire on a timer.** A lease is a fencing number,
  `epoch << 40 | counter`. It ends when its worker's session ends. The brief's
  "expired lease" scenarios become "lease ended by session loss".
- **CodeProof's gate already reads acceptance reports, schema 1.0.0.** They
  have no typed fields for seeds or schedules, and they drop unknown fields.
  Chronos will put those in check attributes and will not define a schema of
  its own.

## Partner inspection

Both partners were cloned read-only with `git clone --depth 1` through the
session's proxy. Neither was attached for push, and nothing was written to
them.

| Partner | Revision | Read by |
|---|---|---|
| ComputeMesh | `4108eea` (v1.2.1) | an agent's reading. Claude checked the lease layout, `MAX_LOSSES`, the fencing condition, the publication comment, the timing constants, and the notes on replication against the files |
| CodeProof | `6682300` (0.34.0) | an agent's reading; the version and the license checked by Claude |

## Verification

All checks ran on Linux, Rust 1.97.0, Temurin JDK 25.

- **`ParitySweep` with the Rust binary** (`tree=clean`, revision `f3f89e2`,
  sources `e23a9f88…`): 87 checks, 87 the same.
- **`ParitySweep` with the Java JAR:** 87 of 87.
- **`ParitySweep` with a script that prints `wrong`:** 87 different, exit
  status 1.
- **`report` on all 47 committed plans:** every table equals the committed one
  below its first line. `verify-evidence` accepts all 47 manifests.
- **The Rust suite and lints:** `cargo test --release` passes 547 unit tests
  and 82 parity tests. fmt and clippy are clean.
- **Java's `verify`:** passes before the commit, with 788 tests and every
  check; `check-docs` is re-run after the last edit.
- **Hosted CI:** the GitHub runs for `ba1f60c` and `f3f89e2` failed with zero
  steps. The annotation names the account's billing block. No test failure
  exists to fix.

## Limitations

- **The partner readings are readings.** They describe one revision each. I3
  must re-check the cited lines it relies on.
- **Not compared on other platforms.** The parity results come from one
  container.
- **No ComputeMesh behavior has been simulated yet.** Every statement about
  ComputeMesh here is modeled behavior.

## AI assistance

Claude wrote ADR-0045, the integration document, the protocol note, the
parity report, `ParitySweep.java`, and this entry, and ran the checks above.
Two agents read the ComputeMesh and CodeProof sources; Claude checked the
claims listed above. The owner set the goal and the constraints in the
IntelligenceOS brief and said "yes" to starting it.
