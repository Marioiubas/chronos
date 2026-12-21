---
title: "ADR-0058 — A two-host model of Sandbox's fences and expiring leases"
type: adr
status: proposed
created: 2026-12-21
updated: 2026-12-21
tags: [chronos]
---

# ADR-0058 — A two-host model of Sandbox's fences and expiring leases

**Status: proposed.** This ADR is on the branch `proposed/sandbox-lease-model`, offered as a draft pull
request stacked on `proposed/sandbox-lifecycle-model` (ADR-0055, itself proposed). Do not merge it until
the owner accepts it, and not before ADR-0055. It amends nothing unless accepted. If accepted, it
extends ADR-0055's scope (the Sandbox lifecycle, modeled behavior only) to fences and leases across two
hosts. It authorizes no change to Sandbox, ComputeMesh, CodeProof, acceptance pins or any accepted ADR.

**Numbering.** 0056 and 0057 are already used by the open ComputeMesh proposal branch
(`proposed/computemesh-1.3.0-rc.5-differential`), and the development branch has its own 0055. 0058 is
the next number free on every branch. Renumbering on acceptance is the owner's call.

## Context

Since ADR-0055 was proposed, Sandbox has built two things on its branch `phase15-leases` (`6c0a0d2`,
both proposals there, neither accepted):

- **Sandbox ADR-068, attempt fencing.** Per host, a start must carry a fence above the highest the broker
  consumed, else it is refused `superseded`. An older running attempt is ended before the newer one
  launches.
- **Sandbox ADR-071, expiring leases.** A fenced request may carry `lease_expires_at`. The scheduler
  renews it while it can reach the host (only the running attempt's own fence; a lapsed lease is never
  revived; a renewal never shortens). The host ends the attempt when the lease lapses by its wall clock.
  **The scheduler's rule:** reassign to another host only after the old lease, plus the scheduler's
  bound on clock skew, plus teardown, has passed. Under the rule at most one attempt runs across hosts.
  Effects already sent must be refused by fence at the receiver.

ADR-071 says of itself that "the Chronos lifecycle model (Chronos ADR-0055) does not include fences or
leases", and that an extension would be proposed here as modeled behavior only. ADR-0055's model is one
host; its hypothesis H3 ("one attempt at a time") fails there because Sandbox did not fence. The
cross-host question needs a second host, a scheduler, partitions and clocks, which ADR-0055's model does
not have. The hazard the rule is meant to close is ComputeMesh's, as Sandbox ADR-071 quotes its failure
notes: in a half-open partition "the same task can be running on two machines".

## Decision

### 1. Scope

- **Kept from ADR-0055 §1.** No policy engine, no cryptography, no connection to Sandbox or ComputeMesh.
  Results are **modeled behavior**, never a finding about either system's code, and satisfy no review
  gate. A counterexample is a *candidate* for Sandbox or ComputeMesh to reproduce. Fixing anything is
  theirs.
- **Read from.** Sandbox ADR-068, ADR-071, the `execution-v1` contract ("Attempt fencing", "Leases
  across hosts") and `brokerd/src/lease.rs`, at `6c0a0d2` (`PIN`), read-only.

### 2. The model (`rust/src/sandbox/leases/`, `sandbox-leases`)

A separate module beside ADR-0055's model. It shares nothing with it but `evidence::Json`.

| Here | Sandbox at the pin |
|---|---|
| `assign`, `reassign` | the scheduler sends `broker.exec/v1` with a higher `fence` and `lease_expires_at` = now + TTL |
| `deliver` | admission: refused `expired` if the lease is not after the host's now, refused `superseded` if the fence is not above the highest consumed; an older attempt on the host is ended first |
| `launch` | the newer attempt launches only once the older one is torn down |
| `renew` | `exec.renew`: the running attempt's own fence only, never a lapsed lease, never shorter |
| `lapse` | the session loop's lease tick: the attempt is ended `expired`/`lease_expired` |
| `reap` | teardown completes; until then the ended attempt may still run |
| `partition`, `heal` | the scheduler loses (regains) contact with a host; a start in flight is lost |
| `effect`, `land` | the attempt sends a request to an external system; it arrives any time later |

- **Time.** Discrete steps, `now` 0 to 10, the scheduler's clock. Each host's clock is `now` plus an
  offset fixed at the start (`clock` events), at most `actual_skew` either way. The scheduler assumes a
  skew bound of 1. A lease lasts 2 steps, teardown at most 1 (the 250 ms kill tick is folded into it).
  A lapse and a due teardown are urgent: time does not pass until the host has acted.
- **The scheduler** reassigns only off a host it has lost contact with, at most twice, and only when
  `now > lease_expires_at + margin` (strictly after). It renews only while it can reach the holder, and
  records the expiry it sent, whether or not the host applied it.
- **Two hosts, each a broker** with its own fence mark and attempts. The workload never finishes on its
  own (the worst case for exclusion). At most one effect is sent.
- **The receiver** is either `unchecked` or `fence-checked`: it refuses an effect whose fence is not the
  scheduler's current one (a lease-fenced commit, as ComputeMesh's).
- **Configurations.** The policy (`rule`, `no-skew-margin`, `no-teardown-margin`, `early-reassign` at
  plain expiry), `actual_skew` within or beyond the bound, whether hosts end attempts on lapse, whether
  hosts fence, and the receiver.

### 3. Properties

**Invariants.**

- **X1** Processes of attempts of the workload never run on both hosts at once (cluster-wide exclusion).
- **P1** Processes of two attempts never run on one host at once (per-host exclusion).
- **E1** The receiver never accepts an effect from an attempt after the scheduler gave the workload a newer
  fence.

**Witnesses** (must be reachable, so an invariant that holds does not hold vacuously):

- **W1** a reassigned attempt runs;
- **W2** a renewal extends a running attempt's lease;
- **W3** a host the scheduler cannot reach ends its attempt on lapse;
- **W4** the fence-checked receiver refuses a stale effect.

### 4. Exhaustive exploration

Breadth-first search over every interleaving, from every pair of clock offsets, with every actor active
at once (no budget subsets are needed: the largest space is 1.24 M states, about 1 s in release). Breadth
first makes each counterexample a shortest one; ties go to the fixed event order.

### 5. Files (fixtures, committed and checked by a test)

- `rust/sandbox/leases/exploration.json` (`chronos-sandbox-lease-exploration/1`): per standard
  configuration, its parameters, states, depth, and each property's shortest path length.
- `rust/sandbox/leases/counterexamples/CONFIG--PROPERTY.json` (`chronos-sandbox-lease-counterexample/1`):
  the configuration, each event with its time and actor (`environment`, `scheduler`, `host`, `attempt`,
  `receiver`), the attempts alive at the end, `"evidence": "modeled behavior"` and
  `"status": "candidate: modeled behavior, to be reproduced or refuted on the real system (Sandbox,
  ComputeMesh)"`.
- The test `committed_lease_fixtures_match_the_model` fails if any file is stale;
  `CHRONOS_SANDBOX_WRITE=1` rewrites them. The directory is separate from ADR-0055's, so neither test
  sees the other's files.

## Results (modeled behavior at `6c0a0d2`)

| Configuration | States | X1 | P1 | E1 |
|---|---|---|---|---|
| `rule` | 515,052 | — | — | 16 steps |
| `rule+fenced-receiver` | 515,052 | — | — | — |
| `early-reassign` | 1,236,516 | 12 steps | — | 12 steps |
| `rule+skew-beyond-bound` (actual skew 2) | 1,202,726 | 15 steps | — | 15 steps |
| `rule+fences-only` (hosts do not end lapsed attempts) | 621,092 | 14 steps | — | 14 steps |

"—" means no violation in the scope. W1–W3 are reached under `rule`; W4 under `rule+fenced-receiver`.

- **(a) The rule holds in the model.** Under `rule`, no reachable state has two attempts alive, though
  reassigned attempts run, renewals extend leases, partitions happen and hosts heal.
- **(b) Counterexamples** (each starts `clock:h1:… clock:h2:… assign:h1 deliver:h1 launch:h1:f1 partition:h1`):
  - `early-reassign`: `tick ×3 reassign:h2 deliver:h2 launch:h2:f2`. h1's clock is one behind, so at
    `now` 3 its lease has only just lapsed by its own clock; h2 launches in the same instant.
  - `rule+skew-beyond-bound`: offsets −2; `tick ×4 lapse:h1:f1 tick reassign:h2 deliver:h2 launch:h2:f2`.
    h1 ends its attempt two steps late; its teardown is still running when h2 launches.
  - `rule+fences-only`: `tick ×5 reassign:h2 deliver:h2 launch:h2:f2`. The scheduler keeps the rule, but
    h1 never ends its attempt: the workload runs on two machines, the documented partition hazard. Fences
    cannot help, because they are per host.
- **(c) A lease alone does not stop a stale effect.** Under `rule`: `effect:h1:f1`, then h1's lease
  lapses and teardown completes, the scheduler reassigns, and only then `land:f1` is accepted. With the
  fence-checked receiver, E1 holds in every configuration, even `early-reassign` and hosts with neither
  lapse nor fences: effect safety comes from the receiver, exclusion from the lease rule.

**Ablation (test `each_ingredient_of_the_rule_is_needed`).** Each of these brings back X1: dropping the
skew margin, dropping the teardown margin, reassigning at plain expiry, real skew beyond the assumed
bound, hosts that do not end lapsed attempts.

**Per-host fences (test `per_host_fences_matter_where_leases_do_not_end_attempts`).** Without lapse and
without fences, a workload handed back to its first host runs twice there (P1, 22 steps). With lapse and
the rule, the model needs no per-host fence for X1 or P1: a stale start reaches its host after its lease,
and is refused as expired. This is a statement about the model's scope (one workload, the scheduler's
rule kept), not a reason to drop fences.

## Limits

- **Small scope.** Two hosts, one workload, at most two reassignments, two partitions and one effect,
  time 0–10, lease 2, skew bound 1, teardown 1. Nothing is claimed beyond that scope.
- **Abstract time.** Steps, not seconds. Clock offsets are fixed per run: no drift, and no backward jump
  (ADR-071 states a backward jump extends an attempt by the jump; that is the skew-beyond-bound case).
- **Renewal is one atomic call.** A delayed renewal, or a lost reply, is not modelled. The scheduler
  records the expiry it sent, which is the safe side.
- **Not modelled.** Daemon crashes and restarts (ADR-0055 has them), suspended hosts, `not_after`, the
  7-day fence retention, the 30 s wait for teardown, the effect's content, and how a real receiver learns
  the current fence.
- **Evidence class.** Modeled behavior only. Nothing here shows that Sandbox's broker or ComputeMesh's
  scheduler behaves this way. Each counterexample is a candidate for them to reproduce with real clocks,
  real partitions and real teardown.

## Alternatives

- **Extend ADR-0055's model with a second host.** Its state is per-host (daemon, CLI, approvals); doubling
  it would multiply a space it already explores in subsets. A separate small model answers the cross-host
  question alone.
- **A receiver that keeps the highest fence it has seen.** It refuses an old effect only after a newer one
  has landed, so a stale effect that arrives first is still accepted. Not modelled; noted for ComputeMesh.
- **Random schedules.** Not exhaustive; ADR-0055's reasoning applies.

## Consequences

- Chronos holds a third external model, pinned to a Sandbox branch that is itself a proposal. If ADR-071
  changes before it merges, this model is re-read at a new pin.
- The fixture schemas are versioned (`/1`). Sandbox or ComputeMesh tests may read them.

## Validation

- `cargo test --release sandbox::leases` (12 tests): the five standard configurations; each violates
  exactly its expected invariants; the rule holds and the witnesses are reached; each ingredient is
  needed; the fences-only counterexample is the partition hazard; the stale-effect order (effect, lapse,
  reassign, land); the fence-checked receiver in every configuration; per-host fences; every path replays
  and is minimal; determinism; the committed fixtures.
- `cargo fmt --check` and `cargo clippy --release --all-targets -- -D warnings` are clean.

## Questions for the owner

1. Is a two-host lease model within the spirit of ADR-0055's scope (Sandbox's lifecycle, modeled
   behavior), or does it need its own amendment of ADR-0045 §6?
2. Should the counterexamples go to ComputeMesh as well as Sandbox, since the scheduler's rule is
   ComputeMesh's to keep?
3. Is the number 0058 acceptable, given the collisions above?

## Relationships

- Extends, if accepted: [ADR-0055](0055-sandbox-lifecycle-model.md) (proposed).
- Reads: Sandbox ADR-068 and ADR-071 (both proposals in Sandbox).
- Related: [ADR-0049](0049-fault-exploration-and-minimization.md),
  [ADR-0052](0052-computemesh-real-system-differential.md).
- AI assistance: written with Claude Code (Opus 5.5).
