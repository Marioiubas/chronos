//! A pixel canvas and the few shapes the charts draw: rectangles, lines with a width and a dash pattern, dots, and
//! text in the embedded font (ADR-0042).
//!
//! Drawing is aliased and exact: every shape covers whole pixels decided by integer steps (Bresenham's line walk), and
//! the only floating-point values are dash lengths along a line, added with IEEE-754 basic operations. The same calls
//! therefore paint the same bytes on every platform. Java draws with anti-aliasing through AWT, so the two charts look
//! alike without being the same image; ADR-0042 records why only the data, not the pixels, must match.

use super::font::{self, Style};
use super::palette::Rgb;
use crate::error::{argument, Result};

/// The largest width or height a canvas may have.
pub const MAX_SIDE: u32 = 16_384;
/// The most pixels a canvas may hold (64 Mi, 192 MiB of RGB).
pub const MAX_PIXELS: u64 = 64 * 1024 * 1024;

/// An RGB image, row by row from the top, three bytes a pixel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Canvas {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl Canvas {
    /// A canvas of one color; both sides from 1 to [`MAX_SIDE`], and at most [`MAX_PIXELS`] in all.
    pub fn new(width: u32, height: u32, color: Rgb) -> Result<Canvas> {
        check_size(width, height)?;
        let pixels = [color.0, color.1, color.2].repeat(width as usize * height as usize);
        Ok(Canvas {
            width,
            height,
            pixels,
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// The RGB bytes, row by row.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// The color at a pixel inside the canvas.
    pub fn get(&self, x: i32, y: i32) -> Option<Rgb> {
        self.index(x, y)
            .map(|i| Rgb(self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]))
    }

    fn index(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x as u32 >= self.width || y as u32 >= self.height {
            return None;
        }
        Some((y as usize * self.width as usize + x as usize) * 3)
    }

    /// Paints one pixel; outside the canvas, nothing.
    pub fn set(&mut self, x: i32, y: i32, color: Rgb) {
        if let Some(i) = self.index(x, y) {
            self.pixels[i..i + 3].copy_from_slice(&[color.0, color.1, color.2]);
        }
    }

    /// Fills the rectangle from `(x, y)` of `width` by `height` pixels, as AWT's `fillRect`.
    pub fn fill_rect(&mut self, x: i32, y: i32, width: i32, height: i32, color: Rgb) {
        for row in y.max(0)..y.saturating_add(height).min(self.height as i32) {
            for column in x.max(0)..x.saturating_add(width).min(self.width as i32) {
                self.set(column, row, color);
            }
        }
    }

    /// A pen of `width` pixels (1 or more) centered on the point, square.
    fn stamp(&mut self, x: i32, y: i32, width: i32, color: Rgb) {
        let before = (width - 1) / 2;
        self.fill_rect(x - before, y - before, width.max(1), width.max(1), color);
    }

    /// A solid line between two points, both ends included.
    pub fn line(&mut self, from: (i32, i32), to: (i32, i32), width: i32, color: Rgb) {
        let mut dash = Dash::solid();
        self.dashed(from, to, width, color, &mut dash);
    }

    /// A line through points, its dash pattern running on across corners as a path's does.
    pub fn polyline(&mut self, points: &[(i32, i32)], width: i32, color: Rgb, pattern: &[u32]) {
        let mut dash = Dash::new(pattern);
        if let [only] = points {
            self.dashed(*only, *only, width, color, &mut dash);
        }
        for pair in points.windows(2) {
            self.dashed(pair[0], pair[1], width, color, &mut dash);
        }
    }

    /// Bresenham's walk from one point to the other, inking the pixels the dash pattern has on.
    fn dashed(
        &mut self,
        from: (i32, i32),
        to: (i32, i32),
        width: i32,
        color: Rgb,
        dash: &mut Dash,
    ) {
        let (mut x, mut y) = from;
        let dx = (to.0 - x).abs();
        let dy = -(to.1 - y).abs();
        let sx = if x < to.0 { 1 } else { -1 };
        let sy = if y < to.1 { 1 } else { -1 };
        let mut error = dx + dy;
        loop {
            if dash.on() {
                self.stamp(x, y, width, color);
            }
            if (x, y) == to {
                break;
            }
            let doubled = 2 * error;
            let mut diagonal = 0;
            if doubled >= dy {
                error += dy;
                x += sx;
                diagonal += 1;
            }
            if doubled <= dx {
                error += dx;
                y += sy;
                diagonal += 1;
            }
            dash.advance(if diagonal == 2 {
                std::f64::consts::SQRT_2
            } else {
                1.0
            });
        }
    }

    /// A filled disc of `radius` pixels around a point.
    pub fn fill_disc(&mut self, center: (i32, i32), radius: i32, color: Rgb) {
        let limit = radius * radius + radius;
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                if dx * dx + dy * dy <= limit {
                    self.set(center.0 + dx, center.1 + dy, color);
                }
            }
        }
    }

    /// Writes `text` with its baseline at `y`, starting at `x`, as AWT's `drawString` places text.
    pub fn text(&mut self, x: i32, y: i32, text: &str, style: Style, color: Rgb) {
        let scale = style.scale.max(1);
        let top = y - font::ASCENT * scale;
        let mut left = x;
        for c in text.chars() {
            let glyph = font::glyph(c);
            for (row, ink) in glyph.ink.iter().enumerate() {
                for (column, on) in ink.iter().enumerate() {
                    if *on {
                        let px = left + column as i32 * scale;
                        let py = top + row as i32 * scale;
                        self.fill_rect(px, py, scale, scale, color);
                        if style.bold {
                            self.fill_rect(px + 1, py, scale, scale, color);
                        }
                    }
                }
            }
            left += glyph.advance() * scale;
        }
    }
}

/// Refuses a canvas side of 0 or above [`MAX_SIDE`], or more than [`MAX_PIXELS`] pixels.
pub fn check_size(width: u32, height: u32) -> Result<()> {
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return argument(format!(
            "An image needs a width and a height from 1 to {MAX_SIDE} pixels, not {width}x{height}"
        ));
    }
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return argument(format!(
            "An image may hold at most {MAX_PIXELS} pixels, not {width}x{height}"
        ));
    }
    Ok(())
}

/// Where a line is in its dash pattern: which dash, and how far into it.
struct Dash {
    pattern: Vec<f64>,
    index: usize,
    into: f64,
}

impl Dash {
    fn solid() -> Dash {
        Dash::new(&[])
    }

    fn new(pattern: &[u32]) -> Dash {
        Dash {
            pattern: pattern.iter().map(|length| f64::from(*length)).collect(),
            index: 0,
            into: 0.0,
        }
    }

    /// True while in a dash rather than a gap; a line without a pattern is always on.
    fn on(&self) -> bool {
        self.pattern.is_empty() || self.index.is_multiple_of(2)
    }

    fn advance(&mut self, distance: f64) {
        if self.pattern.is_empty() {
            return;
        }
        self.into += distance;
        while self.into >= self.pattern[self.index] {
            self.into -= self.pattern[self.index];
            self.index = (self.index + 1) % self.pattern.len();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::palette::{BLACK, WHITE};

    #[test]
    fn sizes_are_bounded() {
        assert!(Canvas::new(0, 5, WHITE).is_err());
        assert!(Canvas::new(5, 0, WHITE).is_err());
        assert!(Canvas::new(MAX_SIDE + 1, 1, WHITE).is_err());
        assert!(
            Canvas::new(MAX_SIDE, MAX_SIDE, WHITE).is_err(),
            "beyond the pixel budget"
        );
        let canvas = Canvas::new(3, 2, WHITE).unwrap();
        assert_eq!(canvas.pixels().len(), 18);
        assert_eq!(canvas.get(2, 1), Some(WHITE));
        assert_eq!(canvas.get(3, 1), None);
        assert_eq!(canvas.get(-1, 0), None);
    }

    #[test]
    fn rectangles_and_lines_cover_the_expected_pixels() {
        let mut canvas = Canvas::new(10, 10, WHITE).unwrap();
        canvas.fill_rect(2, 3, 3, 2, BLACK);
        let inked: Vec<(i32, i32)> = (0..10)
            .flat_map(|y| (0..10).map(move |x| (x, y)))
            .filter(|(x, y)| canvas.get(*x, *y) == Some(BLACK))
            .collect();
        assert_eq!(inked, [(2, 3), (3, 3), (4, 3), (2, 4), (3, 4), (4, 4)]);
        // Shapes beyond the edge are clipped, not wrapped.
        canvas.fill_rect(-5, -5, 100, 1, BLACK);
        canvas.line((9, 9), (20, 20), 1, BLACK);
        assert_eq!(canvas.get(9, 9), Some(BLACK));
        let mut line = Canvas::new(10, 10, WHITE).unwrap();
        line.line((0, 0), (9, 3), 1, BLACK);
        assert_eq!(line.get(0, 0), Some(BLACK));
        assert_eq!(line.get(9, 3), Some(BLACK));
        // One pixel per column for a shallow line.
        for x in 0..10 {
            assert_eq!(
                (0..10).filter(|y| line.get(x, *y) == Some(BLACK)).count(),
                1,
                "column {x}"
            );
        }
    }

    #[test]
    fn dashes_alternate_and_carry_across_corners() {
        let mut canvas = Canvas::new(40, 3, WHITE).unwrap();
        canvas.polyline(&[(0, 1), (19, 1), (39, 1)], 1, BLACK, &[3, 2]);
        let row: String = (0..40)
            .map(|x| {
                if canvas.get(x, 1) == Some(BLACK) {
                    '#'
                } else {
                    '.'
                }
            })
            .collect();
        assert_eq!(row, "###..###..###..###..###..###..###..###..");
        let mut solid = Canvas::new(5, 1, WHITE).unwrap();
        solid.polyline(&[(0, 0), (4, 0)], 1, BLACK, &[]);
        assert!((0..5).all(|x| solid.get(x, 0) == Some(BLACK)));
    }

    #[test]
    fn text_sits_on_its_baseline() {
        let mut canvas = Canvas::new(20, 20, WHITE).unwrap();
        canvas.text(1, 10, "T", Style::PLAIN, BLACK);
        // T's bar is the top row, seven rows above the baseline; its stem reaches the row above the baseline.
        assert!((1..6).all(|x| canvas.get(x, 3) == Some(BLACK)));
        assert_eq!(canvas.get(3, 9), Some(BLACK));
        assert_eq!(canvas.get(3, 10), Some(WHITE));
        let mut bold = Canvas::new(20, 20, WHITE).unwrap();
        bold.text(1, 10, "T", Style::BOLD, BLACK);
        assert_eq!(bold.get(6, 3), Some(BLACK));
        assert_eq!(canvas.get(6, 3), Some(WHITE));
    }
}
