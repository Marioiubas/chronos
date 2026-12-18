//! Axis arithmetic shared by both charts, as Java's `BarChart` computes it: nice axis ends, tick labels, and rounding to
//! pixels. Only IEEE-754 basic operations (exactly rounded on every platform) are used, never a library `log10` or
//! `pow`, so the same data gives the same pixels on every architecture (ADR-0042).

use crate::core::two_decimals;
use crate::error::{argument, Result};

/// Ticks on an axis, both ends included: `TICKS + 1` labels.
pub const TICKS: u32 = 5;

/// The smallest of 1, 2, or 5 times a power of ten that is at least `value`, which must be positive and finite.
///
/// Java computes the power as `10^floor(log10(value))`. Here it is found by stepping through powers of ten, each the
/// nearest double to its exact value, so no platform's `log10` decides an axis.
pub fn nice_ceiling(value: f64) -> Result<f64> {
    if value.is_nan() || value <= 0.0 || !value.is_finite() {
        return argument("Expected a positive finite value");
    }
    let magnitude = power_of_ten_at_most(value);
    for step in [1.0, 2.0, 5.0] {
        if step * magnitude >= value {
            return Ok(step * magnitude);
        }
    }
    Ok(10.0 * magnitude)
}

/// `10^floor(log10(value))` for a positive finite value.
fn power_of_ten_at_most(value: f64) -> f64 {
    let mut exponent: i32 = 0;
    while exponent < 308 && power(exponent + 1) <= value {
        exponent += 1;
    }
    while exponent > -323 && power(exponent) > value {
        exponent -= 1;
    }
    power(exponent)
}

/// 10^exponent as the nearest double, read from its decimal text: Rust's float parsing is correctly rounded on every
/// platform, as `StrictMath.pow(10, k)` is for these values, and exact up to 10^22.
fn power(exponent: i32) -> f64 {
    format!("1e{exponent}").parse().expect("1eN is a number")
}

/// The axis range for data from `lowest` to `highest`: zero, or a nice number below zero, up to a nice number; all-zero
/// data gets 0 to 1, and data below zero alone ends at zero.
pub fn axis_range(lowest: f64, highest: f64) -> Result<(f64, f64)> {
    let min = if lowest < 0.0 {
        -nice_ceiling(-lowest)?
    } else {
        0.0
    };
    let max = if highest > 0.0 {
        nice_ceiling(highest)?
    } else if min < 0.0 {
        0.0
    } else {
        1.0
    };
    Ok((min, max))
}

/// Axis labels: at most two decimals, rounded as Java's `%.2f`, without trailing zeros (so whole numbers have none).
pub fn number(value: f64) -> String {
    let text = two_decimals(value);
    let trimmed = text.trim_end_matches('0');
    trimmed.strip_suffix('.').unwrap_or(trimmed).to_string()
}

/// Java's `Math.round` to an `int`: the closest integer, ties toward positive infinity, saturating at the `int` range.
pub fn round(value: f64) -> i32 {
    if value.is_nan() {
        return 0;
    }
    let floor = value.floor();
    let rounded = if value - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    };
    rounded.clamp(i32::MIN as f64, i32::MAX as f64) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java's `BarChartTest.axisEndsOnANiceNumber`, the arithmetic.
    #[test]
    fn axes_end_on_nice_numbers() {
        for (value, nice) in [
            (1.0, 1.0),
            (3.0, 5.0),
            (7.0, 10.0),
            (12.0, 20.0),
            (250.0, 500.0),
            (0.3, 0.5),
        ] {
            assert_eq!(nice_ceiling(value).unwrap(), nice, "{value}");
        }
        // Powers of ten are their own ceiling; just above one moves to twice it.
        assert_eq!(nice_ceiling(1000.0).unwrap(), 1000.0);
        assert_eq!(nice_ceiling(1000.0001).unwrap(), 2000.0);
        assert_eq!(nice_ceiling(0.01).unwrap(), 0.01);
        assert_eq!(nice_ceiling(0.011).unwrap(), 0.02);
        assert_eq!(nice_ceiling(5e-7).unwrap(), 5e-7);
        assert_eq!(nice_ceiling(1.5e300).unwrap(), 2e300);
        assert!(nice_ceiling(0.0).is_err());
        assert!(nice_ceiling(-1.0).is_err());
        assert!(nice_ceiling(f64::INFINITY).is_err());
        assert!(nice_ceiling(f64::NAN).is_err());
        assert_eq!(axis_range(1.0, 4.0).unwrap(), (0.0, 5.0));
        assert_eq!(axis_range(0.0, 0.0).unwrap(), (0.0, 1.0));
        assert_eq!(axis_range(-4.0, 2.0).unwrap(), (-5.0, 2.0));
        assert_eq!(axis_range(-4.0, -1.0).unwrap(), (-5.0, 0.0));
        assert_eq!(number(3.0), "3");
        assert_eq!(number(0.5), "0.5");
        assert_eq!(number(2.25), "2.25");
        assert_eq!(number(-2.0), "-2");
        assert_eq!(number(0.125), "0.13");
    }

    #[test]
    fn rounding_is_javas() {
        assert_eq!(round(2.5), 3);
        assert_eq!(round(-2.5), -2);
        assert_eq!(round(-2.6), -3);
        assert_eq!(round(0.49999999999999994), 0);
        assert_eq!(round(1e20), i32::MAX);
        assert_eq!(round(f64::NAN), 0);
    }
}
