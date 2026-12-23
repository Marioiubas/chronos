//! The scenario interface of IntelligenceOS milestone I2 (ADR-0046): a versioned JSON scenario file
//! (`chronos-scenario/1`) that names one run, the run's trace as JSON lines (`chronos-trace-json/1`), and its invariant
//! report (`chronos-invariants/1`). Everything here is a simulated result about one finite seeded run: evidence, not a
//! proof, and not a measurement of any real system. File I/O stays in `app`.

pub(crate) mod fields;
pub mod file;
pub mod report;
pub mod trace_json;

#[cfg(test)]
mod tests;

pub use file::{ScenarioFile, SCHEMA};
pub use report::{classify, InvariantReport, FAMILIES, RULES};

/// The evidence class every output of this module carries (ADR-0045).
pub const EVIDENCE_CLASS: &str = "simulated result";

/// The type name a body or note's text starts with: what comes before its first `[`, or its first word.
pub fn kind_of(text: &str) -> &str {
    let end = text.find(['[', ' ']).unwrap_or(text.len());
    &text[..end]
}
