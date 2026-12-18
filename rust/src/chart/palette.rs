//! The charts' colors and dash patterns, the values Java's `BarChart` and `LineChart` use (ADR-0011, ADR-0014).

/// An opaque 8-bit RGB color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rgb(pub u8, pub u8, pub u8);

pub const WHITE: Rgb = Rgb(0xFF, 0xFF, 0xFF);
pub const BLACK: Rgb = Rgb(0x00, 0x00, 0x00);
/// AWT's `Color.DARK_GRAY`, for secondary text.
pub const DARK_GRAY: Rgb = Rgb(0x40, 0x40, 0x40);
/// AWT's `Color.GRAY`, for the axes.
pub const GRAY: Rgb = Rgb(0x80, 0x80, 0x80);

pub const BACKGROUND: Rgb = WHITE;
pub const GRID: Rgb = Rgb(0xE2, 0xE2, 0xE2);
/// A bar chart's bars.
pub const BAR: Rgb = Rgb(0x3C, 0x7D, 0xD9);
/// A bar chart's whiskers, from a group's minimum to its maximum.
pub const WHISKER: Rgb = Rgb(0x30, 0x30, 0x30);

/// Okabe–Ito, readable with common color-vision deficiencies: blue, vermillion, bluish green, reddish purple, orange,
/// sky blue, black, yellow. One per line of a line chart, in data order.
pub const PALETTE: [Rgb; 8] = [
    Rgb(0x00, 0x72, 0xB2),
    Rgb(0xD5, 0x5E, 0x00),
    Rgb(0x00, 0x9E, 0x73),
    Rgb(0xCC, 0x79, 0xA7),
    Rgb(0xE6, 0x9F, 0x00),
    Rgb(0x56, 0xB4, 0xE9),
    Rgb(0x00, 0x00, 0x00),
    Rgb(0xF0, 0xE4, 0x42),
];

/// Dash lengths in pixels, on and off in turn, per line; the first line is solid. They keep lines apart in grayscale.
pub const DASHES: [&[u32]; 8] = [
    &[],
    &[9, 4],
    &[2, 3],
    &[9, 3, 2, 3],
    &[15, 5],
    &[9, 3, 2, 3, 2, 3],
    &[4, 4],
    &[15, 4, 4, 4],
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Java's `LineChartTest.everyLineHasItsOwnColorAndDash`.
    #[test]
    fn every_line_has_its_own_color_and_dash() {
        assert_eq!(PALETTE.len(), crate::chart::data::MAX_LINES);
        assert_eq!(PALETTE.iter().collect::<BTreeSet<_>>().len(), 8);
        assert_eq!(DASHES.iter().collect::<BTreeSet<_>>().len(), 8);
        assert!(DASHES[0].is_empty());
        assert!(DASHES[1..]
            .iter()
            .all(|dash| dash.len() % 2 == 0 && dash.iter().all(|d| *d > 0)));
        assert_eq!(PALETTE[0], Rgb(0x00, 0x72, 0xB2));
        assert_eq!(PALETTE[1], Rgb(0xD5, 0x5E, 0x00));
    }
}
