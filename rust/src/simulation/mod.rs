//! Time and order (Java package `chronos.simulation`): the deterministic scheduler and the seeded generator.

mod scheduler;
mod splitmix64;

pub use scheduler::{Action, DeterministicScheduler};
pub use splitmix64::SplitMix64;
