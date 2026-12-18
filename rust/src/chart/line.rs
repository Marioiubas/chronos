//! A line chart of [`LineData`], with Java's `LineChart` geometry (ADR-0014): each line in its own color and dash
//! pattern, a grid, axis labels, and a legend at the right in data order.

use super::bar::Rect;
use super::data::LineData;
use super::font::{fit, Style};
use super::palette::{Rgb, BACKGROUND, BLACK, DARK_GRAY, DASHES, GRAY, GRID, PALETTE};
use super::raster::{check_size, Canvas};
use super::scale::{axis_range, number, round, TICKS};
use crate::error::{argument, Result};

const LEFT: i32 = 72;
const RIGHT: i32 = 24;
const TOP: i32 = 64;
const BOTTOM: i32 = 56;
const LEGEND: i32 = 260;
/// A line's stroke width in pixels.
const STROKE: i32 = 2;

pub struct LineChart {
    data: LineData,
    width: i32,
    height: i32,
    x_min: f64,
    x_max: f64,
    y_min: f64,
    y_max: f64,
}

impl LineChart {
    pub fn new(data: LineData, width: u32, height: u32) -> Result<LineChart> {
        check_size(width, height)?;
        let (width, height) = (width as i32, height as i32);
        if width < LEFT + RIGHT + LEGEND + 80 || height < TOP + BOTTOM + 40 {
            return argument(format!(
                "The chart needs at least {}x{} pixels",
                LEFT + RIGHT + LEGEND + 80,
                TOP + BOTTOM + 40
            ));
        }
        let points: Vec<_> = data
            .lines
            .iter()
            .flat_map(|line| line.points.iter())
            .collect();
        let left = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
        let right = points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
        let lowest = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
        let highest = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
        let (y_min, y_max) = axis_range(lowest, highest)?;
        Ok(LineChart {
            data,
            width,
            height,
            x_min: left,
            x_max: if right > left { right } else { left + 1.0 },
            y_min,
            y_max,
        })
    }

    pub fn y_min(&self) -> f64 {
        self.y_min
    }

    pub fn y_max(&self) -> f64 {
        self.y_max
    }

    /// The area between the axes; the legend sits to its right.
    pub fn plot(&self) -> Rect {
        Rect {
            x: LEFT,
            y: TOP,
            width: self.width - LEFT - RIGHT - LEGEND,
            height: self.height - TOP - BOTTOM,
        }
    }

    /// Where line `line`'s sample stroke starts in the legend.
    pub fn legend_sample(&self, line: usize) -> (i32, i32) {
        let plot = self.plot();
        (plot.x + plot.width + 20, plot.y + 8 + line as i32 * 22)
    }

    /// The pixel of point `index` of line `line`.
    pub fn point(&self, line: usize, index: usize) -> (i32, i32) {
        let point = self.data.lines[line].points[index];
        (self.x(point.x), self.y(point.y))
    }

    /// Line `line`'s color.
    pub fn color(line: usize) -> Rgb {
        PALETTE[line]
    }

    fn x(&self, value: f64) -> i32 {
        let plot = self.plot();
        round(
            f64::from(plot.x)
                + (value - self.x_min) / (self.x_max - self.x_min) * f64::from(plot.width),
        )
    }

    fn y(&self, value: f64) -> i32 {
        let plot = self.plot();
        round(
            f64::from(plot.y + plot.height)
                - (value - self.y_min) / (self.y_max - self.y_min) * f64::from(plot.height),
        )
    }

    /// Draws the chart onto a new canvas.
    pub fn render(&self) -> Result<Canvas> {
        let mut canvas = Canvas::new(self.width as u32, self.height as u32, BACKGROUND)?;
        // Java lets a long title run off the edge; here it ends in an ellipsis inside the 12-pixel margins.
        let room = self.width - 24;
        canvas.text(
            12,
            26,
            &fit(&self.data.title, room, Style::TITLE),
            Style::TITLE,
            BLACK,
        );
        canvas.text(
            12,
            48,
            &fit(&self.data.subtitle, room, Style::PLAIN),
            Style::PLAIN,
            DARK_GRAY,
        );
        self.draw_grid(&mut canvas);
        for line in 0..self.data.lines.len() {
            self.draw_line(&mut canvas, line);
        }
        self.draw_legend(&mut canvas);
        Ok(canvas)
    }

    fn draw_grid(&self, canvas: &mut Canvas) {
        let plot = self.plot();
        let style = Style::PLAIN;
        for i in 0..=TICKS {
            let value = self.y_min + (self.y_max - self.y_min) * f64::from(i) / f64::from(TICKS);
            let row = self.y(value);
            canvas.line((plot.x, row), (plot.x + plot.width, row), 1, GRID);
            let label = number(value);
            canvas.text(
                plot.x - 8 - style.width(&label),
                row + style.ascent() / 2 - 1,
                &label,
                style,
                DARK_GRAY,
            );
        }
        for i in 0..=TICKS {
            let value = self.x_min + (self.x_max - self.x_min) * f64::from(i) / f64::from(TICKS);
            let label = number(value);
            canvas.text(
                self.x(value) - style.width(&label) / 2,
                plot.y + plot.height + 16,
                &label,
                style,
                DARK_GRAY,
            );
        }
        let x_label = &self.data.x_label;
        canvas.text(
            plot.x + plot.width / 2 - style.width(x_label) / 2,
            plot.y + plot.height + 36,
            x_label,
            style,
            DARK_GRAY,
        );
        canvas.line((plot.x, plot.y), (plot.x, plot.y + plot.height), 1, GRAY);
        let zero = self.y(self.y_min.max(0.0));
        canvas.line((plot.x, zero), (plot.x + plot.width, zero), 1, GRAY);
    }

    fn draw_line(&self, canvas: &mut Canvas, line: usize) {
        let count = self.data.lines[line].points.len();
        if count == 1 {
            canvas.fill_disc(self.point(line, 0), 3, LineChart::color(line));
            return;
        }
        let pixels: Vec<(i32, i32)> = (0..count).map(|i| self.point(line, i)).collect();
        canvas.polyline(&pixels, STROKE, LineChart::color(line), DASHES[line]);
    }

    fn draw_legend(&self, canvas: &mut Canvas) {
        let style = Style::PLAIN;
        for (i, line) in self.data.lines.iter().enumerate() {
            let (x, y) = self.legend_sample(i);
            canvas.polyline(
                &[(x, y), (x + 32, y)],
                STROKE,
                LineChart::color(i),
                DASHES[i],
            );
            let label = fit(&line.label, LEGEND - 60, style);
            canvas.text(x + 40, y + style.ascent() / 2 - 1, &label, style, BLACK);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::data::{Line, Point};

    fn line(label: &str, xy: &[f64]) -> Line {
        Line::new(
            label,
            xy.chunks(2)
                .map(|p| Point::new(p[0], p[1]).unwrap())
                .collect(),
        )
        .unwrap()
    }

    fn sample() -> LineData {
        LineData::new(
            "t",
            "s",
            "tick",
            vec![
                line("flat", &[0.0, 3.0, 20.0, 3.0]),
                line("rising", &[0.0, 0.0, 10.0, 2.0, 20.0, 1.0]),
            ],
        )
        .unwrap()
    }

    fn chart_of(lines: Vec<Line>) -> LineChart {
        LineChart::new(LineData::new("t", "s", "x", lines).unwrap(), 900, 400).unwrap()
    }

    /// Java's `LineChartTest.pointsAreScaledToTheData`.
    #[test]
    fn points_are_scaled_to_the_data() {
        let chart = LineChart::new(sample(), 900, 400).unwrap();
        let plot = chart.plot();
        assert_eq!(chart.y_max(), 5.0);
        assert_eq!(chart.y_min(), 0.0);
        assert_eq!(chart.point(1, 0), (plot.x, plot.y + plot.height));
        assert_eq!(chart.point(0, 1).0, plot.x + plot.width);
        assert_eq!(chart.point(1, 1).0, plot.x + plot.width / 2);
        assert_eq!(chart.point(0, 0).1, chart.point(0, 1).1);
        let base = plot.y + plot.height;
        assert!(((base - chart.point(1, 1).1) - 2 * (base - chart.point(1, 2).1)).abs() <= 1);
        let single = chart_of(vec![line("only", &[5.0, 0.0])]);
        assert_eq!(single.y_max(), 1.0);
        assert_eq!(single.point(0, 0).0, single.plot().x);
        let negative = chart_of(vec![line("dip", &[0.0, -3.0, 1.0, 2.0])]);
        assert_eq!((negative.y_min(), negative.y_max()), (-5.0, 2.0));
        assert_eq!(negative.point(0, 1).1, negative.plot().y);
    }

    fn color_near(canvas: &Canvas, (x, y): (i32, i32), color: Rgb) -> bool {
        (0..=4).any(|dx| (-1..=1).any(|dy| canvas.get(x + dx, y + dy) == Some(color)))
    }

    /// Java's `LineChartTest.paintsLinesWithoutADisplay`.
    #[test]
    fn paints_lines_legend_and_dots() {
        let chart = LineChart::new(sample(), 900, 400).unwrap();
        let canvas = chart.render().unwrap();
        assert_eq!((canvas.width(), canvas.height()), (900, 400));
        assert_eq!(canvas.get(2, 398), Some(BACKGROUND));
        let middle = (
            (chart.point(0, 0).0 + chart.point(0, 1).0) / 2,
            chart.point(0, 0).1,
        );
        assert!((-1..=1).any(|dy| canvas.get(middle.0, middle.1 + dy) == Some(LineChart::color(0))));
        assert!(color_near(
            &canvas,
            chart.legend_sample(0),
            LineChart::color(0)
        ));
        assert!(color_near(
            &canvas,
            chart.legend_sample(1),
            LineChart::color(1)
        ));
        let dot = chart_of_one();
        assert!(color_near(
            &dot.render().unwrap(),
            dot.point(0, 0),
            LineChart::color(0)
        ));
        // The second line is dashed: along its flat legend sample some pixels are paper.
        let (x, y) = chart.legend_sample(1);
        let inked = (x..=x + 32)
            .filter(|px| canvas.get(*px, y) == Some(LineChart::color(1)))
            .count();
        assert!(inked > 10 && inked < 33, "{inked}");
    }

    fn chart_of_one() -> LineChart {
        chart_of(vec![line("one", &[3.0, 1.0])])
    }

    #[test]
    fn sizes_are_validated() {
        assert!(LineChart::new(sample(), 300, 400).is_err());
        assert!(LineChart::new(sample(), 900, 100).is_err());
        assert!(LineChart::new(sample(), 436, 160).is_ok());
    }

    #[test]
    fn eight_lines_draw_in_eight_colors() {
        let lines: Vec<Line> = (0..8)
            .map(|i| line(&format!("l{i}"), &[0.0, i as f64, 10.0, i as f64 + 1.0]))
            .collect();
        let chart = chart_of(lines);
        let canvas = chart.render().unwrap();
        for i in 0..8 {
            assert!(
                color_near(&canvas, chart.legend_sample(i), LineChart::color(i)),
                "line {i}"
            );
        }
    }
}
