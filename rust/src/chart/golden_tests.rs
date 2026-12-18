//! Golden digests: fixed charts must encode to the same bytes on every platform and build (ADR-0042). A change to
//! the font, layout, palette, rasterizer, or encoder changes a digest here, and must come with a new [`ENGINE`]
//! version, since manifests record the engine that drew their charts.

use super::*;
use crate::digest::sha256;

fn digest(canvas: raster::Canvas) -> String {
    sha256::hex_digest(&png::encode(&canvas).unwrap())
}

/// Negative and positive bars, an all-zero bar with no range, multiline and over-long labels, `‰` and `…`.
fn bars() -> String {
    digest(bar_canvas())
}

fn bar_canvas() -> raster::Canvas {
    let data = ChartData::new(
        "golden: bars with a title long enough to be cut off before the right edge of a small chart",
        "mean per group; whiskers min-max",
        vec![
            Bar::new("raft\njitter 0\nloss 0‰", 3.25, 2.0, 4.5).unwrap(),
            Bar::new("negative", -1.5, -2.75, 0.5).unwrap(),
            Bar::new("zero", 0.0, 0.0, 0.0).unwrap(),
            Bar::new("partition-majority-leader-prevote-checkquorum", 12.0, 12.0, 12.0).unwrap(),
        ],
    )
    .unwrap();
    BarChart::new(data, 640, 360).unwrap().render().unwrap()
}

/// A single-point series, a flat series, and a falling one below zero.
fn lines() -> String {
    digest(line_canvas())
}

fn line_canvas() -> raster::Canvas {
    let line = |label: &str, xy: &[f64]| {
        Line::new(
            label,
            xy.chunks(2)
                .map(|p| Point::new(p[0], p[1]).unwrap())
                .collect(),
        )
        .unwrap()
    };
    let data = LineData::new(
        "golden: lines",
        "jitter 2, loss 50‰",
        "tick",
        vec![
            line("one point", &[40.0, 1.0]),
            line("flat", &[0.0, 2.0, 80.0, 2.0]),
            line(
                "falling below zero",
                &[0.0, 3.0, 20.0, 1.0, 60.0, -0.5, 80.0, -1.25],
            ),
        ],
    )
    .unwrap();
    LineChart::new(data, 640, 360).unwrap().render().unwrap()
}

#[test]
fn fixed_charts_encode_to_fixed_bytes() {
    assert_eq!(ENGINE, "chronos-chart/1");
    assert_eq!(
        bars(),
        "7f5a764f8a8e63123811e47fb604a5b490b2e3ba82a9a62133b7c6538a622286"
    );
    assert_eq!(
        lines(),
        "04eec5308ca1971e75ff9430ef3f1020df6fd1d50ec85719930719f4345b180c"
    );
}

#[test]
fn rendering_twice_gives_the_same_bytes() {
    assert_eq!(bars(), bars());
    assert_eq!(lines(), lines());
}

/// With `CHRONOS_GOLDEN_DIR` set, writes the two golden charts there to be looked at; otherwise does nothing.
#[test]
fn golden_charts_can_be_written_for_inspection() {
    let Some(dir) = std::env::var_os("CHRONOS_GOLDEN_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    for (name, canvas) in [
        ("golden-bars.png", bar_canvas()),
        ("golden-lines.png", line_canvas()),
    ] {
        std::fs::write(dir.join(name), png::encode(&canvas).unwrap()).unwrap();
    }
}
