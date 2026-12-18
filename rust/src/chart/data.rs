//! What a chart shows, validated as Java's `ChartData` and `LineData` records are (ADR-0011, ADR-0014).

use crate::error::{argument, Result};

/// One group of a bar chart: its label (lines separated by `\n`), value, and the range around it.
#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    pub label: String,
    pub value: f64,
    pub low: f64,
    pub high: f64,
}

impl Bar {
    pub fn new(label: impl Into<String>, value: f64, low: f64, high: f64) -> Result<Bar> {
        if !value.is_finite()
            || !low.is_finite()
            || !high.is_finite()
            || low > value
            || value > high
        {
            return argument("A bar needs finite low <= value <= high");
        }
        Ok(Bar {
            label: label.into(),
            value,
            low,
            high,
        })
    }
}

/// A bar chart's content: a title, the name of the measured value, and at least one bar.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartData {
    pub title: String,
    pub value_label: String,
    pub bars: Vec<Bar>,
}

impl ChartData {
    pub fn new(
        title: impl Into<String>,
        value_label: impl Into<String>,
        bars: Vec<Bar>,
    ) -> Result<ChartData> {
        if bars.is_empty() {
            return argument("A chart needs at least one bar");
        }
        Ok(ChartData {
            title: title.into(),
            value_label: value_label.into(),
            bars,
        })
    }
}

/// As many lines as a line chart has distinct colors and dash patterns.
pub const MAX_LINES: usize = 8;

/// A point; both coordinates must be finite.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub fn new(x: f64, y: f64) -> Result<Point> {
        if !x.is_finite() || !y.is_finite() {
            return argument("A point needs finite coordinates");
        }
        Ok(Point { x, y })
    }
}

/// One line: its legend label and at least one point, with strictly increasing x.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub label: String,
    pub points: Vec<Point>,
}

impl Line {
    pub fn new(label: impl Into<String>, points: Vec<Point>) -> Result<Line> {
        if points.is_empty() {
            return argument("A line needs at least one point");
        }
        if points.windows(2).any(|pair| pair[1].x <= pair[0].x) {
            return argument("A line's points must go strictly left to right");
        }
        Ok(Line {
            label: label.into(),
            points,
        })
    }
}

/// A line chart's content (ADR-0014): a title, a subtitle, the horizontal axis's name, and 1 to [`MAX_LINES`] lines.
#[derive(Debug, Clone, PartialEq)]
pub struct LineData {
    pub title: String,
    pub subtitle: String,
    pub x_label: String,
    pub lines: Vec<Line>,
}

impl LineData {
    pub fn new(
        title: impl Into<String>,
        subtitle: impl Into<String>,
        x_label: impl Into<String>,
        lines: Vec<Line>,
    ) -> Result<LineData> {
        if lines.is_empty() || lines.len() > MAX_LINES {
            return argument(format!(
                "A line chart needs 1 to {MAX_LINES} lines, not {}",
                lines.len()
            ));
        }
        Ok(LineData {
            title: title.into(),
            subtitle: subtitle.into(),
            x_label: x_label.into(),
            lines,
        })
    }
}

/// Java's `String.lines()`: lines end at `\n`, `\r`, or `\r\n`, and a final terminator adds no empty line.
pub(crate) fn text_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let bytes = text.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\n' => {
                lines.push(&text[start..i]);
                start = i + 1;
            }
            b'\r' => {
                lines.push(&text[start..i]);
                if bytes.get(i + 1) == Some(&b'\n') {
                    i += 1;
                }
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if start < bytes.len() {
        lines.push(&text[start..]);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(label: &str, xy: &[f64]) -> Result<Line> {
        let points = xy
            .chunks(2)
            .map(|p| Point::new(p[0], p[1]))
            .collect::<Result<Vec<_>>>()?;
        Line::new(label, points)
    }

    /// Java's `BarChartTest.valuesAreValidated` and `LineChartTest.dataAndSizeAreValidated`, for the data.
    #[test]
    fn values_are_validated() {
        assert!(Bar::new("x", 5.0, 1.0, 4.0).is_err());
        assert!(Bar::new("x", 1.0, 2.0, 4.0).is_err());
        assert!(Bar::new("x", f64::NAN, 0.0, 1.0).is_err());
        assert!(Bar::new("x", 0.0, 0.0, f64::INFINITY).is_err());
        assert!(ChartData::new("t", "v", vec![]).is_err());
        assert!(LineData::new("t", "s", "x", vec![]).is_err());
        let nine: Vec<Line> = (0..9)
            .map(|i| line(&format!("l{i}"), &[0.0, i as f64]).unwrap())
            .collect();
        assert!(LineData::new("t", "s", "x", nine.clone()).is_err());
        assert_eq!(
            LineData::new("t", "s", "x", nine[..8].to_vec())
                .unwrap()
                .lines
                .len(),
            8
        );
        assert!(line("back", &[2.0, 0.0, 1.0, 0.0]).is_err());
        assert!(line("same", &[1.0, 0.0, 1.0, 0.0]).is_err());
        assert!(Line::new("empty", vec![]).is_err());
        assert!(Point::new(f64::NAN, 0.0).is_err());
        assert!(Point::new(0.0, f64::INFINITY).is_err());
    }

    #[test]
    fn lines_split_as_java_does() {
        assert_eq!(text_lines("a\nb"), ["a", "b"]);
        assert_eq!(text_lines("a\r\nb\rc\n"), ["a", "b", "c"]);
        assert_eq!(text_lines("a\n\nb"), ["a", "", "b"]);
        assert!(text_lines("").is_empty());
    }
}
