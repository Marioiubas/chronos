//! Option parsing shared by the demos, with the Java program's messages.

use crate::error::{argument, Result};
use crate::network::NetworkConditions;
use std::str::FromStr;

/// `seed=N jitter=TICKS loss=PER_MILLE drift=PER_MILLE bandwidth=RECORDS`, each optional, 0 by default.
pub fn conditions(options: &[String]) -> Result<NetworkConditions> {
    let (mut seed, mut jitter, mut loss, mut drift, mut bandwidth) = (0i64, 0i64, 0i32, 0i32, 0i32);
    for option in options {
        let Some((key, value)) = option.split_once('=') else {
            return argument(format!("Expected key=value but got {option}"));
        };
        match key {
            "seed" => seed = number(value)?,
            "jitter" => jitter = number(value)?,
            "loss" => loss = number(value)?,
            "drift" => drift = number(value)?,
            "bandwidth" => bandwidth = number(value)?,
            _ => return argument(format!("Unknown option {key}")),
        }
    }
    NetworkConditions::new(seed, jitter, loss, drift, bandwidth)
}

/// A decimal number as Java's `Long.parseLong` and `Integer.parseInt` read it, with their message on failure.
pub fn number<T: FromStr>(text: &str) -> Result<T> {
    // For ASCII text Rust accepts what Java accepts (an optional sign, then digits) and refuses the same out-of-range
    // values; Java also reads non-ASCII digits, which the port refuses.
    match text.parse::<T>() {
        Ok(value) if !text.is_empty() => Ok(value),
        _ => argument(format!("For input string: \"{text}\"")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(options: &[&str]) -> Vec<String> {
        options.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn reads_the_conditions_and_refuses_bad_options() {
        let parsed = conditions(&strings(&["seed=42", "jitter=3", "loss=150"])).unwrap();
        assert_eq!(parsed, NetworkConditions::seeded(42, 3, 150).unwrap());
        assert_eq!(conditions(&strings(&[])).unwrap(), NetworkConditions::FIXED);
        let message = |options: &[&str]| conditions(&strings(options)).unwrap_err().to_string();
        assert_eq!(message(&["seed"]), "Expected key=value but got seed");
        assert_eq!(message(&["speed=1"]), "Unknown option speed");
        assert_eq!(message(&["seed=x"]), "For input string: \"x\"");
        assert_eq!(
            message(&["loss=1001"]),
            "Loss must be within 0..1000 per mille"
        );
        assert_eq!(
            message(&["loss=99999999999"]),
            "For input string: \"99999999999\""
        );
    }
}
