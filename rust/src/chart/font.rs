//! The charts' font (ADR-0042): a fixed bitmap font compiled into the program, so text looks the same on every machine
//! and no host font is ever read.
//!
//! **Origin and license.** The glyphs below were drawn for Chronos in this file, pixel by pixel, and are not copied from
//! any existing font. They are part of the Chronos source and carry its terms, with no third-party license to track
//! (`docs/02-architecture/chart-font.md` records this). Each glyph is a grid of `#` (ink) and `.` (paper), five columns
//! wide except `‰`, and nine rows tall: rows 0 to 6 stand on the baseline, rows 7 and 8 hang below it for descenders.
//!
//! The font covers printable ASCII, `·` (a middle dot, in the laboratory picture's node labels, ADR-0044), `…` (an
//! ellipsis for shortened labels), and `‰` (per mille, in the charts' subtitles and labels). Any other character draws
//! as [`MISSING`], a hollow box, rather than vanishing.

/// The font's name and version, as manifests record it.
pub const NAME: &str = "chronos-bitmap-5x9/1, drawn for Chronos";

/// Rows above the baseline (the cap height) and below it.
pub const ASCENT: i32 = 7;
pub const DESCENT: i32 = 2;
/// Rows in a glyph.
pub const ROWS: usize = 9;
/// Blank columns after each glyph.
pub const GAP: i32 = 1;

/// Drawn for a character the font does not have.
pub const MISSING: &str = "##### #...# #...# #...# #...# #...# ##### ..... .....";

/// Each glyph's nine rows, separated by spaces.
#[rustfmt::skip]
const GLYPHS: &[(char, &str)] = &[
    (' ', "..... ..... ..... ..... ..... ..... ..... ..... ....."),
    ('!', "..#.. ..#.. ..#.. ..#.. ..#.. ..... ..#.. ..... ....."),
    ('"', ".#.#. .#.#. .#.#. ..... ..... ..... ..... ..... ....."),
    ('#', ".#.#. .#.#. ##### .#.#. ##### .#.#. .#.#. ..... ....."),
    ('$', "..#.. .#### #.#.. .###. ..#.# ####. ..#.. ..... ....."),
    ('%', "##... ##..# ...#. ..#.. .#... #..## ...## ..... ....."),
    ('&', ".##.. #..#. #.#.. .#... #.#.# #..#. .##.# ..... ....."),
    ('\'', "..#.. ..#.. .#... ..... ..... ..... ..... ..... ....."),
    ('(', "...#. ..#.. .#... .#... .#... ..#.. ...#. ..... ....."),
    (')', ".#... ..#.. ...#. ...#. ...#. ..#.. .#... ..... ....."),
    ('*', "..... ..#.. #.#.# .###. #.#.# ..#.. ..... ..... ....."),
    ('+', "..... ..#.. ..#.. ##### ..#.. ..#.. ..... ..... ....."),
    (',', "..... ..... ..... ..... ..... .##.. ..#.. .#... ....."),
    ('-', "..... ..... ..... ##### ..... ..... ..... ..... ....."),
    ('.', "..... ..... ..... ..... ..... .##.. .##.. ..... ....."),
    ('/', "....# ....# ...#. ..#.. .#... #.... #.... ..... ....."),
    ('0', ".###. #...# #..## #.#.# ##..# #...# .###. ..... ....."),
    ('1', "..#.. .##.. ..#.. ..#.. ..#.. ..#.. .###. ..... ....."),
    ('2', ".###. #...# ....# ...#. ..#.. .#... ##### ..... ....."),
    ('3', "##### ...#. ..#.. ...#. ....# #...# .###. ..... ....."),
    ('4', "...#. ..##. .#.#. #..#. ##### ...#. ...#. ..... ....."),
    ('5', "##### #.... ####. ....# ....# #...# .###. ..... ....."),
    ('6', "..##. .#... #.... ####. #...# #...# .###. ..... ....."),
    ('7', "##### ....# ...#. ..#.. .#... .#... .#... ..... ....."),
    ('8', ".###. #...# #...# .###. #...# #...# .###. ..... ....."),
    ('9', ".###. #...# #...# .#### ....# ...#. .##.. ..... ....."),
    (':', "..... .##.. .##.. ..... .##.. .##.. ..... ..... ....."),
    (';', "..... .##.. .##.. ..... .##.. ..#.. .#... ..... ....."),
    ('<', "...#. ..#.. .#... #.... .#... ..#.. ...#. ..... ....."),
    ('=', "..... ..... ##### ..... ##### ..... ..... ..... ....."),
    ('>', ".#... ..#.. ...#. ....# ...#. ..#.. .#... ..... ....."),
    ('?', ".###. #...# ....# ...#. ..#.. ..... ..#.. ..... ....."),
    ('@', ".###. #...# ....# .##.# #.#.# #.#.# .###. ..... ....."),
    ('A', ".###. #...# #...# ##### #...# #...# #...# ..... ....."),
    ('B', "####. #...# #...# ####. #...# #...# ####. ..... ....."),
    ('C', ".###. #...# #.... #.... #.... #...# .###. ..... ....."),
    ('D', "###.. #..#. #...# #...# #...# #..#. ###.. ..... ....."),
    ('E', "##### #.... #.... ####. #.... #.... ##### ..... ....."),
    ('F', "##### #.... #.... ####. #.... #.... #.... ..... ....."),
    ('G', ".###. #...# #.... #.### #...# #...# .#### ..... ....."),
    ('H', "#...# #...# #...# ##### #...# #...# #...# ..... ....."),
    ('I', ".###. ..#.. ..#.. ..#.. ..#.. ..#.. .###. ..... ....."),
    ('J', "..### ...#. ...#. ...#. ...#. #..#. .##.. ..... ....."),
    ('K', "#...# #..#. #.#.. ##... #.#.. #..#. #...# ..... ....."),
    ('L', "#.... #.... #.... #.... #.... #.... ##### ..... ....."),
    ('M', "#...# ##.## #.#.# #.#.# #...# #...# #...# ..... ....."),
    ('N', "#...# #...# ##..# #.#.# #..## #...# #...# ..... ....."),
    ('O', ".###. #...# #...# #...# #...# #...# .###. ..... ....."),
    ('P', "####. #...# #...# ####. #.... #.... #.... ..... ....."),
    ('Q', ".###. #...# #...# #...# #.#.# #..#. .##.# ..... ....."),
    ('R', "####. #...# #...# ####. #.#.. #..#. #...# ..... ....."),
    ('S', ".#### #.... #.... .###. ....# ....# ####. ..... ....."),
    ('T', "##### ..#.. ..#.. ..#.. ..#.. ..#.. ..#.. ..... ....."),
    ('U', "#...# #...# #...# #...# #...# #...# .###. ..... ....."),
    ('V', "#...# #...# #...# #...# #...# .#.#. ..#.. ..... ....."),
    ('W', "#...# #...# #...# #.#.# #.#.# #.#.# .#.#. ..... ....."),
    ('X', "#...# #...# .#.#. ..#.. .#.#. #...# #...# ..... ....."),
    ('Y', "#...# #...# .#.#. ..#.. ..#.. ..#.. ..#.. ..... ....."),
    ('Z', "##### ....# ...#. ..#.. .#... #.... ##### ..... ....."),
    ('[', ".###. .#... .#... .#... .#... .#... .###. ..... ....."),
    ('\\', "#.... #.... .#... ..#.. ...#. ....# ....# ..... ....."),
    (']', ".###. ...#. ...#. ...#. ...#. ...#. .###. ..... ....."),
    ('^', "..#.. .#.#. #...# ..... ..... ..... ..... ..... ....."),
    ('_', "..... ..... ..... ..... ..... ..... ..... ##### ....."),
    ('`', ".#... ..#.. ...#. ..... ..... ..... ..... ..... ....."),
    ('a', "..... ..... .###. ....# .#### #...# .#### ..... ....."),
    ('b', "#.... #.... #.##. ##..# #...# #...# ####. ..... ....."),
    ('c', "..... ..... .###. #.... #.... #...# .###. ..... ....."),
    ('d', "....# ....# .##.# #..## #...# #...# .#### ..... ....."),
    ('e', "..... ..... .###. #...# ##### #.... .###. ..... ....."),
    ('f', "..##. .#..# .#... ###.. .#... .#... .#... ..... ....."),
    ('g', "..... ..... .#### #...# #...# .#### ....# #...# .###."),
    ('h', "#.... #.... #.##. ##..# #...# #...# #...# ..... ....."),
    ('i', "..#.. ..... .##.. ..#.. ..#.. ..#.. .###. ..... ....."),
    ('j', "...#. ..... ..##. ...#. ...#. ...#. ...#. #..#. .##.."),
    ('k', "#.... #.... #..#. #.#.. ##... #.#.. #..#. ..... ....."),
    ('l', ".##.. ..#.. ..#.. ..#.. ..#.. ..#.. .###. ..... ....."),
    ('m', "..... ..... ##.#. #.#.# #.#.# #.#.# #.#.# ..... ....."),
    ('n', "..... ..... #.##. ##..# #...# #...# #...# ..... ....."),
    ('o', "..... ..... .###. #...# #...# #...# .###. ..... ....."),
    ('p', "..... ..... ####. #...# #...# ####. #.... #.... #...."),
    ('q', "..... ..... .#### #...# #...# .#### ....# ....# ....#"),
    ('r', "..... ..... #.##. ##..# #.... #.... #.... ..... ....."),
    ('s', "..... ..... .#### #.... .###. ....# ####. ..... ....."),
    ('t', ".#... .#... ###.. .#... .#... .#..# ..##. ..... ....."),
    ('u', "..... ..... #...# #...# #...# #..## .##.# ..... ....."),
    ('v', "..... ..... #...# #...# #...# .#.#. ..#.. ..... ....."),
    ('w', "..... ..... #...# #...# #.#.# #.#.# .#.#. ..... ....."),
    ('x', "..... ..... #...# .#.#. ..#.. .#.#. #...# ..... ....."),
    ('y', "..... ..... #...# #...# #...# .#### ....# #...# .###."),
    ('z', "..... ..... ##### ...#. ..#.. .#... ##### ..... ....."),
    ('{', "...#. ..#.. ..#.. .#... ..#.. ..#.. ...#. ..... ....."),
    ('|', "..#.. ..#.. ..#.. ..#.. ..#.. ..#.. ..#.. ..#.. ....."),
    ('}', ".#... ..#.. ..#.. ...#. ..#.. ..#.. .#... ..... ....."),
    ('~', "..... ..... .#... #.#.# ...#. ..... ..... ..... ....."),
    ('·', "..... ..... ..... ..#.. ..... ..... ..... ..... ....."),
    ('…', "..... ..... ..... ..... ..... ..... #.#.# ..... ....."),
    ('‰', ".#....#.. #.#..#... .#..#.... ...#..... ..#.#..#. .#.#.##.# #...#..#. ......... ........."),
];

/// The glyph for `c`, as rows of ink; [`MISSING`] when the font lacks it.
pub fn glyph(c: char) -> Glyph {
    let rows = GLYPHS
        .binary_search_by(|(known, _)| known.cmp(&c))
        .map(|i| GLYPHS[i].1)
        .unwrap_or(MISSING);
    Glyph::parse(rows)
}

/// True when the font draws `c` itself rather than the missing-glyph box.
pub fn covers(c: char) -> bool {
    GLYPHS.binary_search_by(|(known, _)| known.cmp(&c)).is_ok()
}

/// A glyph's ink: `ink[row][column]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Glyph {
    pub width: i32,
    pub ink: Vec<Vec<bool>>,
}

impl Glyph {
    fn parse(rows: &str) -> Glyph {
        let ink: Vec<Vec<bool>> = rows
            .split(' ')
            .map(|row| row.chars().map(|c| c == '#').collect())
            .collect();
        let width = ink.first().map_or(0, Vec::len) as i32;
        Glyph { width, ink }
    }

    /// Columns from this glyph's left edge to the next one's.
    pub fn advance(&self) -> i32 {
        self.width + GAP
    }
}

/// How text is drawn: its scale (each font pixel becomes a `scale` by `scale` square) and whether it is bold (drawn a
/// second time one pixel to the right).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    pub scale: i32,
    pub bold: bool,
}

impl Style {
    /// Labels, ticks, legends, and subtitles (Java's 11- and 12-point text).
    pub const PLAIN: Style = Style {
        scale: 1,
        bold: false,
    };
    /// Values above bars (Java's bold 11-point text).
    pub const BOLD: Style = Style {
        scale: 1,
        bold: true,
    };
    /// Titles (Java's bold 16-point text).
    pub const TITLE: Style = Style {
        scale: 2,
        bold: true,
    };

    /// The width of `text` in pixels: every glyph's advance, less the last gap, plus a pixel when bold.
    pub fn width(&self, text: &str) -> i32 {
        if text.is_empty() {
            return 0;
        }
        let advances: i32 = text.chars().map(|c| glyph(c).advance()).sum();
        (advances - GAP) * self.scale + i32::from(self.bold)
    }

    /// Pixels from the baseline up to the top of a capital.
    pub fn ascent(&self) -> i32 {
        ASCENT * self.scale
    }
}

/// `text` shortened with an ellipsis until it fits `width` pixels, as Java's `BarChart.fit` does with font metrics.
pub fn fit(text: &str, width: i32, style: Style) -> String {
    if style.width(text) <= width {
        return text.to_string();
    }
    let mut shortened: Vec<char> = text.chars().collect();
    while !shortened.is_empty()
        && style.width(&format!("{}…", shortened.iter().collect::<String>())) > width
    {
        shortened.pop();
    }
    format!("{}…", shortened.iter().collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every glyph is nine rows of one width, only `#` and `.`, listed once in character order; ASCII is five wide.
    #[test]
    fn the_glyph_table_is_well_formed() {
        assert!(
            GLYPHS.windows(2).all(|pair| pair[0].0 < pair[1].0),
            "sorted, without repeats"
        );
        for (c, rows) in GLYPHS.iter().chain([&('\u{0}', MISSING)]) {
            let rows: Vec<&str> = rows.split(' ').collect();
            assert_eq!(rows.len(), ROWS, "{c:?}");
            assert!(rows.iter().all(|row| row.len() == rows[0].len()), "{c:?}");
            assert!(
                rows.iter()
                    .all(|row| row.bytes().all(|b| b == b'#' || b == b'.')),
                "{c:?}"
            );
            if c.is_ascii() {
                assert_eq!(rows[0].len(), 5, "{c:?}");
            }
        }
        for c in ' '..='~' {
            assert!(covers(c), "{c:?}");
        }
        assert!(covers('…') && covers('‰'));
        assert!(!covers('é'));
        assert_eq!(glyph('é'), Glyph::parse(MISSING));
        // Only a space and the descender rows of most glyphs are blank: each visible character has ink.
        for c in '!'..='~' {
            assert!(glyph(c).ink.iter().flatten().any(|ink| *ink), "{c:?}");
        }
        // Distinct characters look distinct.
        let mut shapes: Vec<&str> = GLYPHS.iter().map(|(_, rows)| *rows).collect();
        shapes.sort_unstable();
        shapes.dedup();
        assert_eq!(shapes.len(), GLYPHS.len());
    }

    #[test]
    fn widths_and_fitting_follow_the_glyphs() {
        assert_eq!(Style::PLAIN.width(""), 0);
        assert_eq!(Style::PLAIN.width("ab"), 11);
        assert_eq!(Style::BOLD.width("ab"), 12);
        assert_eq!(Style::TITLE.width("ab"), 23);
        assert_eq!(Style::PLAIN.width("‰"), 9);
        assert_eq!(fit("short", 200, Style::PLAIN), "short");
        let long = "partition-minority-leader with a very long suffix";
        let fitted = fit(long, 60, Style::PLAIN);
        assert!(fitted.ends_with('…'));
        assert!(long.starts_with(fitted.trim_end_matches('…')));
        assert!(Style::PLAIN.width(&fitted) <= 60);
        assert_eq!(fit(long, 1, Style::PLAIN), "…");
    }
}
