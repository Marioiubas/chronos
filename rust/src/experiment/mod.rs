//! Experiment measures over a run's trace (ADR-0011, ADR-0014), ported from Java's `chronos.experiment` as the
//! demos need them (ADR-0041). Plans, the runner, and reports come later.

mod timeline;

pub use timeline::{Series, TimeMetric, Timeline};

#[cfg(test)]
mod timeline_tests;
