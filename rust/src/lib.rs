//! The part of Chronos in Rust that checks an evidence bundle and writes its IntelligenceOS envelope (ADR-0072). The
//! simulator and the models that write bundles arrive with later parts; nothing here runs a simulation.

pub mod app;
pub mod digest;
pub mod envelope;
pub mod error;
pub mod evidence;
pub mod provenance;
