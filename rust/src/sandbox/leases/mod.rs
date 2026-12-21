//! ADR-0058 (proposed): fences and expiring leases across two hosts, explored exhaustively at a small scope.
//!
//! It is **modeled behavior**, read from Sandbox's ADR-068 (attempt fencing), ADR-071 (expiring leases) and the
//! `execution-v1` contract ("Attempt fencing", "Leases across hosts") at [`PIN`] (read-only). It is not Sandbox
//! code, runs nothing of it, and is not a proof of how Sandbox or ComputeMesh behave. A counterexample here is a
//! *candidate*: it says what to try on the real systems, not that they fail.
//!
//! The model has a scheduler, two hosts each with a broker, an effect receiver, discrete time, host clocks
//! skewed from the scheduler's, partitions between the scheduler and a host, lease grants, renewals and lapses,
//! per-host fences, teardown that takes time, and reassignment. Its central question is ADR-071's claim: a
//! scheduler that reassigns only after the old lease, plus its clock-skew bound, plus teardown, has passed has
//! at most one attempt running across hosts; and a lease alone does not stop an effect already sent.

pub mod check;
pub mod explore;
pub mod model;
pub mod step;

#[cfg(test)]
mod tests;

/// The model's name in fixtures.
pub const MODEL: &str = "sandbox-leases";
/// The Sandbox revision the semantics were read from (branch `phase15-leases`, ADR-071 as proposed there).
pub const PIN: &str = "6c0a0d23974c665b1645c8b504ab59a37a89668a";
/// Schema of a counterexample file.
pub const COUNTEREXAMPLE_SCHEMA: &str = "chronos-sandbox-lease-counterexample/1";
/// Schema of the exploration summary.
pub const EXPLORATION_SCHEMA: &str = "chronos-sandbox-lease-exploration/1";
