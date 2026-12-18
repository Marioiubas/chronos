//! A bar chart of [`ChartData`], with Java's `BarChart` geometry (ADR-0011): one bar per group at its value, a whisker
//! over its range, the value above it, and the label below. Every position is computed from the data and the size as
//! Java computes it, so the tests can find each bar where Java's tests do.

use super::data::{text_lines, ChartData};
use super::font::{fit, Style};
use super::palette::{BACKGROUND, BAR, BLACK, DARK_GRAY, GRAY, GRID, WHISKER};
use super::raster::{check_size, Canvas};
use super::scale::{axis_range, number, round, TICKS};
use crate::core::two_decimals;
use crate::error::{argument, Result};

const LEFT: i32 = 72;
const RIGHT: i32 = 24;
const TOP: i32 = 64;
/// The least room under the axis; more label lines get more.
const BOTTOM: i32 = 72;
const LABEL_FIRST_LINE: i32 = 18;
const LABEL_LINE_HEIGHT: i32 = 15;

/// A rectangle: its left and top edges, width, and height, as AWT's `Rectangle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

pub struct BarChart {
    data: ChartData,
    width: i32,
    height: i32,
    bottom: i32,
    axis_min: f64,
    axis_max: f64,
}

impl BarChart {
    pub fn new(data: ChartData, width: u32, height: u32) -> Result<BarChart> {
        check_size(width, height)?;
        let (width, height) = (width as i32, height as i32);
        if width < LEFT + RIGHT + 40 || height < TOP + BOTTOM + 40 {
            return argument(format!(
                "The chart needs at least {}x{} pixels",
                LEFT + RIGHT + 40,
                TOP + BOTTOM + 40
            ));
        }
        let lines = data
            .bars
            .iter()
            .map(|bar| text_lines(&bar.label).len() as i32)
            .max()
            .unwrap_or(1);
        let bottom = BOTTOM.max(LABEL_FIRST_LINE + (lines - 1) * LABEL_LINE_HEIGHT + 8);
        if height - TOP - bottom < 40 {
            return argument(format!("The chart is too short for {lines} label lines"));
        }
        let lowest = data
            .bars
            .iter()
            .map(|bar| bar.low)
            .fold(f64::INFINITY, f64::min);
        let highest = data
            .bars
            .iter()
            .map(|bar| bar.high)
            .fold(f64::NEG_INFINITY, f64::max);
        let (axis_min, axis_max) = axis_range(lowest, highest)?;
        Ok(BarChart {
            data,
            width,
            height,
            bottom,
            axis_min,
            axis_max,
        })
    }

    pub fn axis_min(&self) -> f64 {
        self.axis_min
    }

    pub fn axis_max(&self) -> f64 {
        self.axis_max
    }

    /// The area between the axes; the room below it grows with the longest label.
    pub fn plot(&self) -> Rect {
        Rect {
            x: LEFT,
            y: TOP,
            width: self.width - LEFT - RIGHT,
            height: self.height - TOP - self.bottom,
        }
    }

    /// The pixel row of a value on the vertical axis.
    pub fn y(&self, value: f64) -> i32 {
        let plot = self.plot();
        let fraction = (value - self.axis_min) / (self.axis_max - self.axis_min);
        round(f64::from(plot.y + plot.height) - fraction * f64::from(plot.height))
    }

    fn slot(&self) -> i32 {
        self.plot().width / self.data.bars.len() as i32
    }

    /// The rectangle of bar `index`, from the zero line to its value.
    pub fn bar(&self, index: usize) -> Rect {
        let plot = self.plot();
        let slot = self.slot();
        let bar_width = (slot * 3 / 5).clamp(4, 90);
        let x = plot.x + slot * index as i32 + (slot - bar_width) / 2;
        let value = self.data.bars[index].value;
        let top = self.y(value.max(0.0));
        let bottom = self.y(value.min(0.0));
        Rect {
            x,
            y: top,
            width: bar_width,
            height: (bottom - top).max(0),
        }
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
            &fit(&self.data.value_label, room, Style::PLAIN),
            Style::PLAIN,
            DARK_GRAY,
        );
        self.draw_grid(&mut canvas);
        for index in 0..self.data.bars.len() {
            self.draw_bar(&mut canvas, index);
        }
        Ok(canvas)
    }

    fn draw_grid(&self, canvas: &mut Canvas) {
        let plot = self.plot();
        for i in 0..=TICKS {
            let value =
                self.axis_min + (self.axis_max - self.axis_min) * f64::from(i) / f64::from(TICKS);
            let row = self.y(value);
            canvas.line((plot.x, row), (plot.x + plot.width, row), 1, GRID);
            let label = number(value);
            let style = Style::PLAIN;
            canvas.text(
                plot.x - 8 - style.width(&label),
                row + style.ascent() / 2 - 1,
                &label,
                style,
                DARK_GRAY,
            );
        }
        canvas.line((plot.x, plot.y), (plot.x, plot.y + plot.height), 1, GRAY);
        canvas.line(
            (plot.x, self.y(0.0)),
            (plot.x + plot.width, self.y(0.0)),
            1,
            GRAY,
        );
    }

    fn draw_bar(&self, canvas: &mut Canvas, index: usize) {
        let bar = &self.data.bars[index];
        let rect = self.bar(index);
        canvas.fill_rect(rect.x, rect.y, rect.width, rect.height.max(1), BAR);
        let center = rect.x + rect.width / 2;
        if bar.high > bar.low {
            let (low, high) = (self.y(bar.low), self.y(bar.high));
            canvas.line((center, low), (center, high), 2, WHISKER);
            canvas.line((center - 6, low), (center + 6, low), 2, WHISKER);
            canvas.line((center - 6, high), (center + 6, high), 2, WHISKER);
        }
        let value = two_decimals(bar.value);
        let top = rect.y.min(self.y(bar.high));
        canvas.text(
            center - Style::BOLD.width(&value) / 2,
            top - 5,
            &value,
            Style::BOLD,
            BLACK,
        );
        let slot = self.slot();
        for (i, line) in text_lines(&bar.label).into_iter().enumerate() {
            let line = fit(line, slot - 6, Style::PLAIN);
            let baseline = self.y(self.axis_min) + LABEL_FIRST_LINE + i as i32 * LABEL_LINE_HEIGHT;
            canvas.text(
                center - Style::PLAIN.width(&line) / 2,
                baseline,
                &line,
                Style::PLAIN,
                BLACK,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::data::Bar;

    fn data(bars: &[(&str, f64, f64, f64)]) -> ChartData {
        let bars = bars
            .iter()
            .map(|(l, v, lo, hi)| Bar::new(*l, *v, *lo, *hi).unwrap())
            .collect();
        ChartData::new("t", "v", bars).unwrap()
    }

    fn sample() -> ChartData {
        data(&[
            ("a", 2.0, 1.0, 4.0),
            ("b\nsecond line", 4.0, 4.0, 4.0),
            ("c", 0.0, 0.0, 0.0),
        ])
    }

    /// Java's `BarChartTest.axisEndsOnANiceNumber`, for the chart.
    #[test]
    fn the_axis_ends_on_a_nice_number() {
        let chart = BarChart::new(sample(), 600, 400).unwrap();
        assert_eq!((chart.axis_min(), chart.axis_max()), (0.0, 5.0));
        assert_eq!(
            BarChart::new(data(&[("z", 0.0, 0.0, 0.0)]), 600, 400)
                .unwrap()
                .axis_max(),
            1.0
        );
        let negative = BarChart::new(data(&[("n", -3.0, -4.0, 2.0)]), 600, 400).unwrap();
        assert_eq!((negative.axis_min(), negative.axis_max()), (-5.0, 2.0));
        let below = BarChart::new(data(&[("n", -3.0, -4.0, -1.0)]), 600, 400).unwrap();
        assert_eq!((below.axis_min(), below.axis_max()), (-5.0, 0.0));
    }

    /// Java's `BarChartTest.barsArePlacedAndScaledByValue`.
    #[test]
    fn bars_are_placed_and_scaled_by_value() {
        let chart = BarChart::new(sample(), 600, 400).unwrap();
        let plot = chart.plot();
        assert_eq!(chart.y(0.0), plot.y + plot.height);
        assert_eq!(chart.y(5.0), plot.y);
        let (a, b, c) = (chart.bar(0), chart.bar(1), chart.bar(2));
        assert_eq!(a.y + a.height, b.y + b.height);
        assert!((b.height - 2 * a.height).abs() <= 1);
        assert_eq!(c.height, 0);
        assert!(a.x + a.width < b.x && b.x + b.width < c.x);
        assert_eq!(a.width, b.width);
        let tall = BarChart::new(data(&[("1\n2\n3\n4\n5\n6", 1.0, 1.0, 1.0)]), 600, 400).unwrap();
        assert_eq!(tall.plot().height, plot.height - (18 + 5 * 15 + 8 - 72));
        let many = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15";
        assert!(BarChart::new(data(&[(many, 1.0, 1.0, 1.0)]), 600, 300).is_err());
        let lone = BarChart::new(data(&[("x", 1.0, 1.0, 1.0)]), 600, 400).unwrap();
        let bar = lone.bar(0);
        assert_eq!(bar.width, 90);
        assert_eq!(bar.x + bar.width / 2, lone.plot().x + lone.plot().width / 2);
        // A negative value hangs below the zero line.
        let negative = BarChart::new(data(&[("n", -3.0, -4.0, 2.0)]), 600, 400).unwrap();
        let hanging = negative.bar(0);
        assert_eq!(hanging.y, negative.y(0.0));
        assert_eq!(hanging.y + hanging.height, negative.y(-3.0));
    }

    /// Java's `BarChartTest.paintsBarsWhiskersAndBackground`.
    #[test]
    fn paints_bars_whiskers_and_background() {
        let chart = BarChart::new(sample(), 600, 400).unwrap();
        let canvas = chart.render().unwrap();
        assert_eq!((canvas.width(), canvas.height()), (600, 400));
        let a = chart.bar(0);
        let center = a.x + a.width / 2;
        assert_eq!(canvas.get(a.x + 3, a.y + a.height / 2), Some(BAR));
        assert_eq!(canvas.get(center, chart.y(3.0)), Some(WHISKER));
        let b = chart.bar(1);
        assert_eq!(
            canvas.get(b.x + 3, b.y - 3 - (chart.y(4.0) - chart.y(5.0)) / 2),
            Some(BACKGROUND)
        );
        // A zero bar is still a one-pixel line on the axis.
        let c = chart.bar(2);
        assert_eq!(canvas.get(c.x + 3, c.y), Some(BAR));
    }

    #[test]
    fn sizes_are_validated() {
        assert!(BarChart::new(sample(), 100, 100).is_err());
        assert!(BarChart::new(sample(), 135, 400).is_err());
        assert!(BarChart::new(sample(), 136, 176).is_ok());
        assert!(BarChart::new(sample(), 20_000, 400).is_err());
    }

    /// The same data draws the same pixels, every time.
    #[test]
    fn rendering_is_repeatable() {
        let first = BarChart::new(sample(), 600, 400).unwrap().render().unwrap();
        let second = BarChart::new(sample(), 600, 400).unwrap().render().unwrap();
        assert_eq!(first, second);
    }
}
