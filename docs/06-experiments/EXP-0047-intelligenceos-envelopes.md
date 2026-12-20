---
title: "EXP-0047 — Does IntelligenceOS ingest Chronos's envelopes and treat them as ADR-0050 intends?"
type: experiment
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# EXP-0047 — Does IntelligenceOS ingest Chronos's envelopes and treat them as ADR-0050 intends?

This record tests `chronos envelope` and the data path of
[ADR-0050](../05-decisions/0050-reliability-studio-and-envelopes.md) against a
real `intelos` built from IntelligenceOS's source. The runs behind the
envelopes are **simulated results**: Chronos's educational Raft and its
ComputeMesh 1.2.1 model, in logical time. Nothing was measured on hardware.
The IntelligenceOS workspaces were scratch directories, built and used only on
this machine; nothing was sent anywhere. The Studio itself was not run.

## Question and hypothesis

1. **Does `intelos` accept every envelope** `chronos envelope` writes, with the
   status Chronos chose?
   *Counterexample:* a refused envelope, or a record with another status.
2. **Do posture and gates treat them as intended:** a failed invariant fails
   its gate, a passing run passes its own, `info` records count for nothing, and
   a simulation never meets a requirement on a real system's source?
3. **Is ingest idempotent** for the same envelope bytes, and are the bytes
   deterministic?
4. **Does `bind=` make a record stale** when the bound commit moves or the
   bound manifest changes, and fresh again when they are restored?

## Method and controls

- **Chronos:** `rust/target/release/chronos` built from `5469d43` with a clean
  tree (`chronos provenance`: `tree=clean`).
- **IntelligenceOS:** `intelos` 0.1.0 at
  `cc06e28f1fc6f5f0f4f87f2bedb70ef25d19914f14fb518b625caaef8ed860c7`, a
  read-only clone, built with `cargo build --release --locked --bin intelos`
  into a scratch target directory. The build took 1 min 46 s, exited 0, and
  left the clone unchanged (`git status` clean). It was only run locally.
- **Bundles:**
  - `chronos scenario` for the five files in `rust/scenarios/`;
  - `chronos minimize` of the committed `computemesh-worker-crash-r11.json`
    (EXP-0046), which also writes its minimized run's `scenario` bundle;
  - the five committed exploration bundles in `rust/benchmarks/results/`
    (built at `5ed71c4`, clean).
- **`chronos envelope DIR env`** for each bundle directory, twice into two
  directories, compared with `cmp`.
- **`intelos init ws`**, then `intelos -C ws ingest envelope FILE` for each of
  the 12 envelopes, `status`, `gate -r …`, `log`, and `verify`.
- **Staleness:** a local clone of the Chronos repository at `5469d43` as the
  bound repository (so the real checkout was not touched), `envelope … bind=`,
  a second workspace, then an empty commit in that clone, and separately one
  byte appended to the bound manifest, each restored afterwards.

## Reproducibility record

- **Source:** branch `claude/blissful-gates-63nq3i` at `5469d43`.
- **Toolchain:** Rust 1.97.0 on Linux 6.18.44 x86_64, executed 2026-12-20.
- **Tests:** `rust/src/envelope/tests.rs` (6) and
  `rust/src/app/envelope_run_tests.rs` (2) check the status rules, the
  envelope's fields against the schema's rules by hand, determinism, and
  refusals (`cargo test --release`: 618 unit tests, one ignored, and 82 parity
  tests, all passing).
- **Envelope digests** (SHA-256, first 16 hex digits):
  `power-later-torn-scenario-envelope.json` `9eba3a5de9c1c689`,
  `computemesh-partition-scenario-envelope.json` `6a9192589c2741c7`,
  `raft-power-loss-explore-envelope.json` `b03b2ece96273af7`. They depend on the
  build's revision and sources.
- The scratch shell commands are not committed.

## Observations

**Envelopes and ingest.** All 12 envelopes were written, and the second run
gave the same bytes. `intelos` recorded each one (`recorded #1` to `#12`):

| Envelope | `kind` | `status` |
|---|---|---|
| computemesh-partition | `simulation_run` | pass (9 invariants held, 2 not exercised) |
| computemesh-power-normal | `simulation_run` | pass, "2 hypotheses failed (reported only)" |
| computemesh-worker-crash | `simulation_run` | pass, "1 hypothesis failed (reported only)" |
| computemesh-worker-crash-r11-min | `simulation_run` | pass, "1 hypothesis failed (reported only)" |
| power-later-torn | `simulation_run` | fail (1 invariant failed) |
| prevote-lossy | `simulation_run` | pass (13 held, 6 not exercised) |
| computemesh-worker-crash-r11-min (minimize) | `simulation_minimization` | info |
| the five explorations | `simulation_exploration` | info |

Ingesting `power-later-torn`'s envelope again printed "already recorded as #9"
and appended nothing. `intelos verify`: "ledger OK: 12 records, chain intact".

**Posture and gates:**

| Command | Result |
|---|---|
| `status` | posture FAIL (5 pass, 1 fail, 0 inconclusive); the `info` records are not listed |
| `gate -r chronos` | 1, FAIL: "simulation:raft/power-later-torn is fail" |
| `gate -r chronos/simulation:computemesh-1.2.1/computemesh-partition` | 0, PASS |
| `gate -r chronos/simulation:raft/power-later-torn` | 1, FAIL |
| `gate -r chronos/simulation:raft/raft-power-loss` (an exploration) | 3, INCONCLUSIVE: "no evidence" |
| `gate -r computemesh` | 3, INCONCLUSIVE: "no evidence" |
| `gate -r codeproof` | 3, INCONCLUSIVE: "no evidence" |

`log --source chronos --kind simulation_exploration` listed the five
explorations.

**Staleness** (`prevote-lossy`, bound to the clone at `5469d43`):

| Step | Posture |
|---|---|
| ingested | PASS (1 pass) |
| an empty commit in the bound clone | INCONCLUSIVE; gate exit 3: "is stale (evidence is for commit 5469d435168e, HEAD is now aada5fd82170)" |
| the clone reset to `5469d43` | PASS |
| one byte appended to the bound manifest | INCONCLUSIVE |
| the manifest restored | PASS |

## Analysis and limitations

- **Question 1: supported** for 12 envelopes of three kinds and both models.
- **Question 2: supported**, with one consequence ADR-0050 did not foresee: a
  workspace's overall posture includes simulation records. Ingesting a run that
  fails by design (EXP-0042's torn writes) turned the whole workspace FAIL. The
  subjects keep a simulation from meeting `computemesh` or `codeproof`
  requirements, but `intelos status` has no way to set a source aside. Until
  IntelligenceOS has one, designed counterexamples should be ingested as
  contracts (ADR-0048, `expect=detected`), or into a workspace kept for
  simulations. The [specification](../../RELIABILITY_STUDIO_SPEC.md) records
  this as an open question for IntelligenceOS's maintainers.
- **Question 3: supported:** identical bytes, and no second record.
- **Question 4: supported** for one commit and one byte.
- **Not tested:**
  - the Studio (Next.js) in live mode; no Studio view exists yet;
  - the control API (`intelos api`) and MCP ingest (`record_evidence`), whose
    idempotency hashes the arguments, not the file;
  - a build from an unclean tree end to end (the unit tests cover its status);
  - other IntelligenceOS revisions.
- **Not reviewed.** The bundles and envelopes are unsealed; IntelligenceOS
  records them as given. Anyone who can write a bundle can recompute its
  digests.

## Run history

- **2026-12-20, first trial.** The same steps, with `intelos -C ws init`, which
  does not take `-C` and created the workspace in the current directory; the
  ingests then failed with "not an Intelligence OS workspace". Redone with
  `intelos init ws`.
- **2026-12-20, this record.** `5469d43`, clean tree, Rust 1.97.0, Linux, and
  `intelos` at `cc06e28`. Results as tabled.
- **2026-12-20, follow-up (not a re-run of this record).** The posture finding
  led to [ADR-0051](../05-decisions/0051-shared-simulation-evidence-contract.md).
  IntelligenceOS's draft pull request reproduces this experiment's ledger in
  its own tests, through the library and through the `intelos` binary. With
  that change, the workspace verdict is operational-only: it is inconclusive
  when there is no operational evidence. The `power-later-torn` failure stays
  a FAIL in the simulation group, and `gate -r chronos` still exits 1. The
  results tabled above describe IntelligenceOS at `cc06e28` and remain its
  released behaviour until that pull request is reviewed and merged.
