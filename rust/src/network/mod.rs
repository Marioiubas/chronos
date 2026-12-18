//! The virtual network (Java package `chronos.network`; ADR-0006, ADR-0007): nodes as behaviors driven by one
//! deterministic scheduler, links with latency, seeded jitter and loss, timers on each node's clock, faults,
//! client inputs, and a trace of everything that happened, in the `chronos-trace/4` text format.
//!
//! The Java network takes any `MessageBody` and any `Observation`; the port is generic over a [`Protocol`] that
//! names one body type and one note type, so a node matches on an enum instead of testing classes.

mod clock;
pub(crate) use clock::require_rate;
mod simulated;
mod topology;
pub mod trace_format;
mod values;

#[cfg(test)]
mod tests;

pub use simulated::{NodeBehavior, NodeContext, SimulatedNetwork};
pub use topology::{Mesh, Topology};
pub use values::{
    Control, DropReason, Link, Message, MessageBody, NetworkConditions, Protocol, StreamDraws,
    TraceEvent,
};

/// The stream domains of ADR-0007, ADR-0029, and ADR-0038: every stream is keyed by the seed, its domain, and
/// its consumer.
pub(crate) const LINK_DOMAIN: i64 = 1;
pub(crate) const NODE_DOMAIN: i64 = 2;
pub(crate) const CLOCK_DOMAIN: i64 = 3;
pub(crate) const DISK_DOMAIN: i64 = 4;
