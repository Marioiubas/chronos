//! Bar and line charts as PNG files, with the standard library alone (ADR-0042, after Java's `chronos.chart`,
//! ADR-0011 and ADR-0014). Like Java's package it sees no other part of Chronos except the error type and the
//! two-decimal formatting of `core`, so the simulation never depends on drawing.
//!
//! The parts, each its own module: what a chart shows ([`data`]), axis arithmetic ([`scale`]), colors and dashes
//! ([`palette`]), the embedded font ([`font`]), pixels and shapes ([`raster`]), the two chart layouts ([`bar`],
//! [`line`]), and PNG encoding ([`png`]).

/// The chart engine's version: charts of the same data from the same engine version are the same bytes.
pub const ENGINE: &str = "chronos-chart/1";

pub mod bar;
pub mod data;
pub mod font;
pub mod line;
pub mod palette;
pub mod png;
pub mod raster;
pub mod scale;

#[cfg(test)]
mod golden_tests;

pub use bar::BarChart;
pub use data::{Bar, ChartData, Line, LineData, Point, MAX_LINES};
pub use line::LineChart;
