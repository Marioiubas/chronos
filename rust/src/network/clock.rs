//! A node's clock (ADR-0024, ADR-0029): a reading that runs at a rate in parts per thousand of true time, from
//! the tick and reading of its last change.

use crate::error::{argument, exact, Result};

pub(crate) const EXACT: u32 = 1000;
pub(crate) const MAX_RATE: u32 = 4000;

#[derive(Debug, Clone)]
pub(crate) struct NodeClock {
    anchor_tick: i64,
    anchor_reading: i64,
    rate: u32,
}

impl Default for NodeClock {
    fn default() -> Self {
        NodeClock {
            anchor_tick: 0,
            anchor_reading: 0,
            rate: EXACT,
        }
    }
}

impl NodeClock {
    /// The reading at true tick `tick`, rounded down.
    pub(crate) fn reading(&self, tick: i64) -> Result<i64> {
        self.require_not_before(tick)?;
        let elapsed = exact((tick - self.anchor_tick).checked_mul(self.rate as i64))?;
        Ok(self.anchor_reading + elapsed / EXACT as i64)
    }

    /// The first true tick, not before `now`, at which the reading reaches `due`.
    pub(crate) fn tick_at(&self, due: i64, now: i64) -> Result<i64> {
        self.require_not_before(now)?;
        let scaled = exact((due - self.anchor_reading).checked_mul(EXACT as i64))?;
        let ticks = ceil_div(scaled, self.rate as i64);
        Ok(now.max(exact(self.anchor_tick.checked_add(ticks))?))
    }

    pub(crate) fn rate(&self) -> u32 {
        self.rate
    }

    pub(crate) fn set_rate(&mut self, tick: i64, rate: u32) -> Result<()> {
        require_rate(rate as i64)?;
        self.anchor_reading = self.reading(tick)?;
        self.anchor_tick = tick;
        self.rate = rate;
        Ok(())
    }

    fn require_not_before(&self, tick: i64) -> Result<()> {
        if tick < self.anchor_tick {
            return argument(format!(
                "Tick {tick} precedes the clock's last change at {}",
                self.anchor_tick
            ));
        }
        Ok(())
    }
}

pub(crate) fn require_rate(rate: i64) -> Result<()> {
    if rate < 1 || rate > MAX_RATE as i64 {
        return argument(format!(
            "A clock rate must be 1 to {MAX_RATE} per thousand, not {rate}"
        ));
    }
    Ok(())
}

/// Java's `Math.ceilDiv` for a positive divisor: the quotient rounded toward positive infinity.
fn ceil_div(dividend: i64, divisor: i64) -> i64 {
    let quotient = dividend / divisor;
    if dividend % divisor > 0 {
        quotient + 1
    } else {
        quotient
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exact_clock_reads_true_time() {
        let clock = NodeClock::default();
        assert_eq!(clock.reading(37).unwrap(), 37);
        assert_eq!(clock.tick_at(40, 37).unwrap(), 40);
        assert_eq!(clock.tick_at(10, 37).unwrap(), 37);
    }

    #[test]
    fn a_fast_clock_reaches_a_reading_early_and_rounds_up_the_tick() {
        let mut clock = NodeClock::default();
        clock.set_rate(10, 1500).unwrap();
        assert_eq!(clock.reading(10).unwrap(), 10);
        assert_eq!(clock.reading(13).unwrap(), 14);
        // Reading 15 is reached 5 * 1000 / 1500 = 3.33 ticks after tick 10: at tick 14.
        assert_eq!(clock.tick_at(15, 10).unwrap(), 14);
    }

    #[test]
    fn rates_and_ticks_are_checked() {
        let mut clock = NodeClock::default();
        assert!(clock.set_rate(0, 0).is_err());
        assert!(clock.set_rate(0, 4001).is_err());
        clock.set_rate(5, 500).unwrap();
        assert!(clock.reading(4).is_err());
    }
}
