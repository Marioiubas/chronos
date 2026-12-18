//! Values every package shares: logical time and node identity (Java package `chronos.core`).

use crate::error::{argument, Result};
use std::fmt;

/// Immutable non-negative logical time. One tick has no physical duration. The range is Java's `long`
/// range from 0, so that overflow happens where the Java code's does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SimTime(u64);

impl SimTime {
    pub const ZERO: SimTime = SimTime(0);
    const MAX_TICKS: u64 = i64::MAX as u64;

    /// A time from a signed tick count; negative time is refused.
    pub fn new(ticks: i64) -> Result<SimTime> {
        if ticks < 0 {
            return argument("Simulation time must be non-negative");
        }
        Ok(SimTime(ticks as u64))
    }

    /// A time from a tick count known to be in range (a literal, or a count derived from valid times).
    pub const fn at(ticks: u64) -> SimTime {
        assert!(ticks <= Self::MAX_TICKS, "Simulation time out of range");
        SimTime(ticks)
    }

    pub const fn ticks(self) -> u64 {
        self.0
    }

    /// This time advanced by a non-negative tick delta; overflow is an error instead of wrapping.
    pub fn plus(self, delta_ticks: i64) -> Result<SimTime> {
        if delta_ticks < 0 {
            return argument("Tick delta must be non-negative");
        }
        match self.0.checked_add(delta_ticks as u64) {
            Some(t) if t <= Self::MAX_TICKS => Ok(SimTime(t)),
            _ => argument("long overflow"),
        }
    }
}

/// Stable identity of a virtual node, numbered from 1, ordered numerically, shown as `nK`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(u32);

impl NodeId {
    pub fn new(number: i64) -> Result<NodeId> {
        if number < 1 || number > i32::MAX as i64 {
            return argument("Node numbers start at 1");
        }
        Ok(NodeId(number as u32))
    }

    /// A node number known to be valid.
    pub const fn of(number: u32) -> NodeId {
        assert!(number >= 1, "Node numbers start at 1");
        NodeId(number)
    }

    pub const fn number(self) -> u32 {
        self.0
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "n{}", self.0)
    }
}

/// `String.format(Locale.ROOT, "%.2f", value)` as Java computes it: the shortest decimal digits that read back as the
/// double, rounded half up to two decimals. Rust's `{:.2}` rounds the exact binary value instead, which differs at
/// ties such as 0.125 (Java 0.13) and at values just below one such as 1.005 (Java 1.01).
pub fn two_decimals(value: f64) -> String {
    let negative = value.is_sign_negative() && value != 0.0;
    // Rust's `{:e}` prints the shortest digits that read back as the double, as Java's do.
    let scientific = format!("{:e}", value.abs());
    let (mantissa, exponent) = scientific.split_once('e').expect("scientific notation");
    let exponent: i32 = exponent.parse().expect("an exponent");
    let digits: Vec<u8> = mantissa
        .bytes()
        .filter(|b| *b != b'.')
        .map(|b| b - b'0')
        .collect();
    // The value is 0.d1d2d3... times 10^(exponent + 1); as an integer count of hundredths, with the rest for rounding.
    let point = exponent + 1; // digits before the decimal point
    let mut hundredths: Vec<u8> = Vec::new();
    let keep = point + 2; // digits through the hundredths
    let mut round_up = false;
    if keep <= 0 {
        // Below 0.005 in magnitude unless exactly at the first dropped digit.
        round_up = keep == 0 && digits[0] >= 5;
    } else {
        for i in 0..keep as usize {
            hundredths.push(*digits.get(i).unwrap_or(&0));
        }
        if let Some(&next) = digits.get(keep as usize) {
            round_up = next >= 5;
        }
    }
    let mut number: u128 = hundredths.iter().fold(0u128, |n, d| n * 10 + *d as u128);
    if round_up {
        number += 1;
    }
    let whole = number / 100;
    let fraction = number % 100;
    // Java keeps the sign of a negative value that rounds to zero ("-0.00").
    format!("{}{whole}.{fraction:02}", if negative { "-" } else { "" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sim_time_rejects_negative_time() {
        assert!(matches!(
            SimTime::new(-1),
            Err(crate::error::Error::Argument(_))
        ));
    }

    #[test]
    fn sim_time_compares_full_range_without_overflow() {
        let max = SimTime::new(i64::MAX).unwrap();
        assert!(SimTime::ZERO < max);
        assert!(max > SimTime::ZERO);
        assert_eq!(SimTime::at(4), SimTime::at(4));
    }

    #[test]
    fn sim_time_plus_adds_non_negative_deltas() {
        assert_eq!(SimTime::at(7), SimTime::at(3).plus(4).unwrap());
        assert_eq!(SimTime::at(3), SimTime::at(3).plus(0).unwrap());
    }

    #[test]
    fn sim_time_plus_rejects_negative_delta_and_overflow() {
        assert!(SimTime::at(3).plus(-1).is_err());
        assert!(SimTime::new(i64::MAX).unwrap().plus(1).is_err());
    }

    #[test]
    fn node_id_rejects_numbers_below_one() {
        assert!(NodeId::new(0).is_err());
        assert!(NodeId::new(-1).is_err());
    }

    #[test]
    fn node_id_orders_numerically_and_renders_short_name() {
        // Text order would put n10 before n2; node order must be numeric.
        let mut ids = vec![NodeId::of(10), NodeId::of(2), NodeId::of(1)];
        ids.sort();
        assert_eq!(vec![NodeId::of(1), NodeId::of(2), NodeId::of(10)], ids);
        assert_eq!("n10", NodeId::of(10).to_string());
        assert_eq!(NodeId::of(3), NodeId::of(3));
    }
}
