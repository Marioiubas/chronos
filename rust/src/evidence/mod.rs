//! Evidence bundles (ADR-0042): manifests that tie a command's files to the experiment, the inputs, and the build that
//! produced them, written transactionally and checked by `verify-evidence`. Machine-readable JSON, so that other tools
//! can distribute runs, check evidence, or ingest results without parsing Chronos's own formats. Nothing here signs
//! anything; signing is a separate, review-gated feature outside Chronos.

pub mod bundle;
pub mod json;
pub mod verify;

pub use bundle::{Artifact, Bundle, Runs};
pub use json::Json;
pub use verify::{verify, Verdict};
