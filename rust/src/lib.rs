//! Chronos in Rust: a port of the Java deterministic distributed-systems laboratory, checked byte for byte
//! against the Java golden fixtures (ADR-0041). The modules mirror the Java packages and their dependency rules.

pub mod acceptance;
pub mod app;
pub mod chart;
pub mod codeproof;
pub mod computemesh;
pub mod consensus;
pub mod constellation;
pub mod core;
pub mod differential;
pub mod digest;
pub mod envelope;
pub mod error;
pub mod evidence;
pub mod experiment;
pub mod exploration;
pub mod intelos;
pub mod lab;
pub mod network;
pub mod neuralsurgeon;
pub mod picture;
pub mod provenance;
pub mod sandbox;
pub mod scenario;
pub mod simulation;
pub mod target;
