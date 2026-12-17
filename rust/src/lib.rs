//! Chronos in Rust: a port of the Java deterministic distributed-systems laboratory, checked byte for byte
//! against the Java golden fixtures (ADR-0041). The modules mirror the Java packages and their dependency rules.

pub mod app;
pub mod consensus;
pub mod core;
pub mod error;
pub mod experiment;
pub mod lab;
pub mod network;
pub mod simulation;
