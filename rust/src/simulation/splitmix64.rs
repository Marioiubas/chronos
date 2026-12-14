//! SplitMix64 pseudo-random stream (Steele, Lea, and Flood, 2014), written out so its output depends only on
//! this source (ADR-0007). Not cryptographic. One value is one stream; derive independent streams with
//! [`SplitMix64::stream`]. Arithmetic wraps as Java's `long` does, so both ports draw the same values.

use crate::error::{argument, Result};

/// Generator identity recorded in trace headers.
pub const IDENTITY: &str = "splitmix64";

const GOLDEN_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;

#[derive(Debug, Clone)]
pub struct SplitMix64 {
    state: u64,
    draws: u64,
}

impl SplitMix64 {
    pub const IDENTITY: &'static str = IDENTITY;

    pub fn new(seed: i64) -> SplitMix64 {
        SplitMix64 {
            state: seed as u64,
            draws: 0,
        }
    }

    /// The stream for a seed and an ordered list of keys, such as a domain and a link's endpoints. Different
    /// keys give unrelated streams, independent of which other streams exist or were created first.
    pub fn stream(seed: i64, keys: &[i64]) -> SplitMix64 {
        let mut derived = seed as u64;
        for &key in keys {
            derived = mix(derived ^ mix((key as u64).wrapping_add(GOLDEN_GAMMA)));
        }
        SplitMix64 {
            state: derived,
            draws: 0,
        }
    }

    /// The next 64 pseudo-random bits, as Java's signed `long`.
    pub fn next_long(&mut self) -> i64 {
        self.draws += 1;
        self.state = self.state.wrapping_add(GOLDEN_GAMMA);
        mix(self.state) as i64
    }

    /// A uniform value in `[0, bound)`; rejection sampling avoids modulo bias.
    pub fn next_bounded(&mut self, bound: i64) -> Result<i64> {
        if bound <= 0 {
            return argument("Bound must be positive");
        }
        loop {
            let bits = ((self.next_long() as u64) >> 1) as i64;
            let value = bits % bound;
            // bits - value starts a block of `bound` consecutive values; if it runs past i64::MAX (the sum
            // overflows, as Java's long does) the block is incomplete, so draw again.
            if (bits - value).wrapping_add(bound - 1) >= 0 {
                return Ok(value);
            }
        }
    }

    /// Number of 64-bit draws taken from this stream so far, including rejected ones.
    pub fn draws(&self) -> u64 {
        self.draws
    }
}

fn mix(z: u64) -> u64 {
    let z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_published_reference_outputs() {
        let mut generator = SplitMix64::new(1234567);
        for expected in [
            6457827717110365317u64,
            3203168211198807973,
            9817491932198370423,
            4593380528125082431,
            16408922859458223821,
        ] {
            assert_eq!(expected as i64, generator.next_long());
        }
        assert_eq!(0xE220A8397B1DCDAFu64 as i64, SplitMix64::new(0).next_long());
    }

    #[test]
    fn bounded_draws_stay_in_range_and_are_roughly_uniform() {
        let mut generator = SplitMix64::new(7);
        let mut counts = [0u64; 3];
        for _ in 0..30_000 {
            let value = generator.next_bounded(3).unwrap();
            assert!((0..3).contains(&value));
            counts[value as usize] += 1;
        }
        for count in counts {
            assert!(count > 9_500 && count < 10_500);
        }
        assert_eq!(0, generator.next_bounded(1).unwrap());
        assert!(generator.next_bounded(0).is_err());
        assert!(generator.next_bounded(-5).is_err());
    }

    #[test]
    fn rejection_sampling_redraws_incomplete_blocks() {
        // For bound 2^62 + 1 the 63-bit range holds one complete block and one two values short, so about half
        // of all raw draws are rejected.
        let bound = (1i64 << 62) + 1;
        let mut generator = SplitMix64::new(99);
        for _ in 0..1_000 {
            let value = generator.next_bounded(bound).unwrap();
            assert!(value >= 0 && value < bound);
        }
        assert!(generator.draws() > 1_500 && generator.draws() < 2_500);
    }

    fn first_draws(mut generator: SplitMix64) -> Vec<i64> {
        (0..4).map(|_| generator.next_long()).collect()
    }

    #[test]
    fn keyed_streams_depend_only_on_seed_and_keys() {
        let first = first_draws(SplitMix64::stream(42, &[1, 2, 3]));
        SplitMix64::stream(42, &[9, 9]).next_long();
        assert_eq!(first, first_draws(SplitMix64::stream(42, &[1, 2, 3])));
        assert_ne!(first, first_draws(SplitMix64::stream(42, &[1, 3, 2])));
        assert_ne!(first, first_draws(SplitMix64::stream(43, &[1, 2, 3])));
        assert_eq!(
            first_draws(SplitMix64::new(42)),
            first_draws(SplitMix64::stream(42, &[]))
        );
    }

    #[test]
    fn counts_every_draw() {
        let mut generator = SplitMix64::new(1);
        assert_eq!(0, generator.draws());
        generator.next_long();
        generator.next_bounded(10).unwrap();
        assert_eq!(2, generator.draws());
    }
}
