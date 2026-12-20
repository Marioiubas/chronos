---
title: "ADR-0055 — A model of Sandbox's execution lifecycle (revocation, approvals, expiry, cancellation, restarts, stale leases)"
type: adr
status: proposed
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# ADR-0055 — A model of Sandbox's execution lifecycle

**Status: proposed.** This ADR is on the branch `proposed/sandbox-lifecycle-model`, offered as a
draft pull request. Do not merge it until the owner accepts it. Accepting it would amend
[ADR-0045](0045-intelligenceos-reliability-engine.md) §6 for Sandbox's lifecycle only (see
[Decision §1](#1-what-it-amends-and-what-it-keeps)). It would authorize no change to Sandbox,
CodeProof, Alpha 001, acceptance pins or Noetform. The Sandbox side lives in Sandbox, under Sandbox's
own ADR-063 and its own draft pull request.

## Context

Sandbox's roadmap Phase 8 ("Chronos reliability laboratory") asks for four things:

- model Sandbox's actual session, approval, credential, policy and execution lifecycle;
- investigate races between revocation, approval, expiry, cancellation, restarts and stale scheduler
  leases;
- turn counterexamples into executable regression tests;
- compare simulated results with real fault-injection experiments.

The roadmap's guidance for Chronos is:

- "Use Chronos to model Sandbox's authorization and session lifecycle."
- "Chronos simulation findings should become executable Sandbox regression tests. Simulation alone does
  not establish that the real security boundary holds."

ADR-0045 §6 says Sandbox scenarios are questions for the owners, that Chronos implements no policy
engine, and that its runs satisfy no review gate. A lifecycle model does not conflict with any of
that: it needs no policy engine. It does, however, go beyond "scenarios written as questions",
because it explores Sandbox's semantics and states invariants about them. That widening needs an
ADR first.

## Decision

### 1. What it amends and what it keeps

- **Amended (Sandbox lifecycle only).** Chronos may hold an executable model of Sandbox's execution
  lifecycle, explore it exhaustively within a stated scope, and publish counterexamples and
  scenario predictions as files.
- **Kept.**
  - Chronos implements no policy engine and no cryptography.
  - Whether a request passes policy is not modelled; only the lifecycle decisions around it are.
  - The model's results are **modeled behavior** (ADR-0045's first evidence class), never a finding
    about Sandbox's code.
  - Its runs satisfy no review gate.
  - A counterexample is a *candidate*. It says what to try on the real system.
  - It becomes a finding only when a Sandbox test reproduces it on the real code.
  - Fixing it is Sandbox's decision.
- **No connection.** The model reads Sandbox's source at a pinned revision (read-only) and never runs
  or calls Sandbox. As in every model, it uses no sockets.

### 2. The model (`rust/src/sandbox/`, `sandbox-lifecycle`)

The model is a state machine, read from Sandbox at `ee6ab8b` (`PIN`). Each event is one atomic step of
the real system:

| Event | Sandbox at the pin |
|---|---|
| `start`, `retry` | `exec::admit`: expiry, then the revocation book (attempt and workload scopes) |
| `launch` | `Daemon::start` launches the sandbox *before* the session loop subscribes to revocations |
| `check` | the loop's revocation branch; one check is due at subscription (`mark_changed`) |
| `exit`, `finish` | the workload ends; the loop sees it, writes the result, tears down (kill, `approvals.unregister`) |
| `stop`, `deadline` | `session.stop` (cancellation) and the request's `not_after` |
| `revoke` | `revocation::revoke`: the audit row, the persistent book, then every loop is woken |
| `ask`, `grant`, `grant-apply`, `deny` | `Registry::request`, `grant_json` (the row first, then `grant_until`), `deny_json` |
| `daemon:crash`, `daemon+cli:crash`, `daemon:restart` | `brokerd` killed (with or without the `broker exec` CLI) and started again |

- The session loop's `select!` is unbiased, so `check` and `finish` race.
- Approvals live in memory and are lost with the daemon. The revocation book persists.
- The platform is a parameter.
  - On Linux, bubblewrap's `--die-with-parent` ends a sandbox with its daemon.
  - On macOS nothing does: the sandbox outlives the daemon unless something stops it.
- Two attempts of one workload model a scheduler sending a stale lease again.
- Each proposed fix from Sandbox ADR-063 is a separate flag, so the model can show that each one is
  *needed* and not just sufficient:
  - `cli-sweep`;
  - `start-sweep`;
  - `result-recheck`;
  - `atomic-grant`.

### 3. Properties

**Invariants.** A violation is a candidate defect.

- **L2** No `succeeded` result follows a matching, active revocation already on record.
- **L3** Nothing of a session runs after its result.
- **L4** No process the daemon lost track of runs beside a session it supervises.
- **A1** No `approval.granted` follows an active revocation of its session.
- **A2** Every `approval.granted` row takes effect.
- **A3** A denial is final.

**Hypotheses.** These are documented limits, expected to fail.

- **H1** A revoked attempt never runs again. It fails because revocations expire.
- **H2** No launch happens under an active revocation. It fails because admission and launch are two
  steps. The first check is meant to end such a run.
- **H3** One attempt runs at a time. It fails because Sandbox does not fence attempts; the scheduler
  must.

### 4. Small-scope exhaustive exploration

The five actors are:

- the revoker;
- the stale lease;
- the crash;
- the approver;
- the canceller.

Together they multiply the space to about 10^8 states. The explorer therefore runs a breadth-first
search over every budget with at most three actors active: 26 budgets per configuration, about
1.1–2.4 M states each, about 7 s in release. It keeps, for each property, the shortest counterexample
across budgets, ties broken by its labels.

- **Minimal paths.** Breadth first means each path is minimal in length. No minimizer is needed
  (ADR-0049's `minimize` works on scenario files, not on this model).
- **Replay.** A path found under a smaller budget replays under the full budget, and the tests replay
  it.

### 5. Files (fixtures, committed and checked by a test)

- `rust/sandbox/exploration.json` (`chronos-sandbox-exploration/1`): per configuration, the states
  explored and the length of the shortest violation of each property.
- `rust/sandbox/counterexamples/CONFIG--PROPERTY.json` (`chronos-sandbox-counterexample/1`):
  - the path, each event marked `external` (a scheduler, operator or environment action) or
    `system` (the daemon's own step);
  - the resulting audit rows;
  - the live processes;
  - `"status": "candidate: to be confirmed or refuted on the real system"`.
- `rust/sandbox/predictions/SCENARIO.json` (`chronos-sandbox-prediction/1`): twelve named scenarios,
  with each configuration's predicted results, peak processes, whether anything ran after its
  result, and the invariants violated.
  - `replayable` says whether a real harness can order the external events. The other scenarios are
    internal races that only a white-box test can force.
- The test `committed_fixtures_match_the_model` fails if any file is stale. `CHRONOS_SANDBOX_WRITE=1`
  rewrites them.

## What is on this branch

- `rust/src/sandbox/`:
  - `mod.rs`: pin, schemas;
  - `model.rs`: state, configuration, fixes;
  - `step.rs`: events and transitions;
  - `check.rs`: properties;
  - `explore.rs`: exploration, replay, JSON;
  - `scenario.rs`: scenarios and predictions;
  - `tests.rs`: 12 tests.
- `rust/sandbox/`: the fixtures above.
- No existing output changes. `cargo test --release` passes 653 + 82 tests. `cargo clippy -D warnings`
  and `cargo fmt --check` are clean. The Java project is untouched.

## Results (modeled behavior at `ee6ab8b`)

| Property | linux-pin | macos-pin | linux-fixed | macos-fixed |
|---|---|---|---|---|
| L2 no success after revocation | 5 steps | 5 steps | — | — |
| L3 nothing runs after result | — | **3 steps** | — | — |
| L4 no orphan beside a session | — | 6 steps | — | — |
| A1 no grant after revocation | 5 steps | 5 steps | — | — |
| A2 no grant row without grant | 5 steps | 5 steps | — | — |
| A3 deny is final | — | — | — | — |
| H1, H2, H3 (expected) | fail | fail | fail | fail |

"—" means no violation in the small scope. Shortest paths:

- **L3 (macOS):** `start launch daemon:crash`. The CLI reports `broker_unavailable` while the workload
  runs on.
- **L4 (macOS):** the same crash, then `daemon:restart retry launch`: the orphan and the new attempt
  write at once.
- **L2:** `start launch exit revoke finish`. The result is `succeeded` though the revocation was recorded
  first. With `check` before `exit`, the unbiased `select!` gives the same.
- **A1:** `start launch revoke ask grant`. `grant_json` checks capability revocation, not session or
  workload revocation.
- **A2:** `start launch ask grant daemon:crash`, or a session ending between the row and
  `grant_until`.

**Ablation (test `every_fix_is_needed_on_macos`).** Removing any one fix brings back its invariant:

| Fix removed | Invariant that returns |
|---|---|
| `cli-sweep` | L3 |
| `start-sweep` | L4, through `daemon+cli:crash` (no CLI is left to sweep) |
| `result-recheck` | L2 |
| `atomic-grant` | A1 and A2 |

On Linux the two sweeps are not needed in the model, because the parent-death signal does their work.

## A spot-check on the real system, before the model

Run on macOS 26, Sandbox at `ee6ab8b`, a local release build:

- A 12-second `broker exec` workload wrote a counter once a second.
- `brokerd` was killed with SIGKILL after 3 s.
- The CLI exited 125 with `error` / `broker_unavailable` and the message "lost the connection to
  brokerd; the session was stopped".
- **The workload ran on to the end** (12 writes and a final marker).
- What held:
  - Seatbelt still applied;
  - the proxy died with the daemon, so the orphan had no network and no credentials.

This matches L3's prediction for `macos-pin`. Sandbox's ADR-063 owns the regression test that
reproduces it, the fix, and the comparison of every replayable scenario with the real system.

## Alternatives

- **Scenarios as questions only (ADR-0045 §6 as written).** Rejected for this phase: the roadmap asks
  for counterexamples, and a question cannot find an interleaving.
- **Random schedules over the full budget.** Not exhaustive, and a found path would need shrinking.
  Small-scope exhaustive search finds minimal paths and says what it did not cover.
- **Model the proxy, policy or credentials.** Out of scope (no policy engine, no cryptography). Their
  lifecycle effect (a proxy dies with the daemon) is stated, not modelled.
- **A `chronos-scenario/1` model with `explore` and `minimize`.** Those take seeded runs and axes.
  Lifecycle races are interleavings, not seeds, so the new model explores the interleavings itself.

## Consequences

- Chronos holds a second external model. It is pinned and labelled modeled behavior, and it is stale
  when Sandbox changes the semantics it reads. A new pin is a recorded re-read, as E1 was for
  ComputeMesh.
- The fixture files are a contract Sandbox's tests may read. Their schemas are versioned (`/1`).
- Three hypotheses document real limits:
  - revocations expire;
  - admission precedes launch;
  - Sandbox does not fence attempts.
  Turning any of them into an invariant would be a Sandbox decision.

## Validation

- `cargo test --release sandbox::` covers:
  - the exact sets violated at the pin;
  - only H1–H3 with every fix;
  - every fix needed (macOS) and the sweeps not needed on Linux;
  - each counterexample replays and is minimal;
  - determinism;
  - every scenario runs where its steps exist;
  - the committed fixtures.
- The real-system comparison is Sandbox's, recorded under its ADR-063.

## Questions for the owner

1. Is the amendment of ADR-0045 §6 acceptable as scoped in §1 (lifecycle only, no policy engine,
   candidates rather than findings)?
2. Should the fixtures be pinned into Sandbox by digest (as the simulation-evidence contract is, ADR-0051)
   or copied with the Chronos revision recorded?
3. Is three actors the right small scope, or should CI also run a larger, slower scope?

## Relationships

- Amends, if accepted: [ADR-0045](0045-intelligenceos-reliability-engine.md) §6 (Sandbox lifecycle
  only).
- Follows the proposal precedent of [ADR-0053](0053-computemesh-1.3-differential-campaign.md).
- Related: [ADR-0049](0049-fault-exploration-and-minimization.md) (exploration),
  [ADR-0052](0052-computemesh-real-system-differential.md) (predictions compared with real runs).
- AI assistance: written with Claude Code (Opus 5.5).
