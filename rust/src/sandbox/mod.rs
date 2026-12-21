//! ADR-0055 (proposed): a model of Sandbox's execution lifecycle, explored exhaustively for races between
//! revocation, approvals, expiry, cancellation, daemon restarts and stale scheduler leases.
//!
//! It is **modeled behavior**, read from Sandbox's source at [`PIN`] (read-only): `brokerd`'s session loop
//! (`server.rs`), admission (`exec.rs`), scoped revocation (`revocation.rs`), step-up approvals
//! (`approvals.rs`), and teardown (`session/running.rs`). It is not Sandbox code and runs nothing of it. A
//! counterexample here is a *candidate*: it says what to try on the real system, not that the real system
//! fails. Sandbox turns the ones that hold into its own regression tests; nothing here satisfies a review gate.
//!
//! The model has no policy engine and no cryptography (ADR-0045 §6): whether a request is admitted on policy
//! grounds is not modelled, only the lifecycle decisions around it.

pub mod check;
pub mod explore;
pub mod leases;
pub mod model;
pub mod scenario;
pub mod step;

#[cfg(test)]
mod tests;

/// The model's name in fixtures.
pub const MODEL: &str = "sandbox-lifecycle";
/// The Sandbox revision the semantics were read from.
pub const PIN: &str = "ee6ab8b800485b75c3978074569395bf16a17b68";
/// Schema of a counterexample file.
pub const COUNTEREXAMPLE_SCHEMA: &str = "chronos-sandbox-counterexample/1";
/// Schema of a scenario-prediction file.
pub const PREDICTION_SCHEMA: &str = "chronos-sandbox-prediction/1";
