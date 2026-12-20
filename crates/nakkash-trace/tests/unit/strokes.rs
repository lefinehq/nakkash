//! Unit tests for `src/strokes.rs`: widths across a line, cuts, joins.

use super::*;

/// A band from `top` to `bottom` (px, fractional) across a grid, its
/// edge pixels covered by their share.
fn band(top: f64, bottom: f64) -> Grid<f32> {
    Grid::from_fn(40, 20, |_, y| {
        let (a, b) = (y as f64, y as f64 + 1.0);
        (b.min(bottom) - a.max(top)).max(0.0) as f32
    })
}

#[test]
fn the_width_across_a_line_is_its_coverage_integral() {
    for (top, bottom) in [(8.0, 11.0), (8.3, 9.8), (7.5, 12.5), (9.25, 10.25)] {
        let cover = band(top, bottom);
        let (width, offset) = across(&cover, [20.5, 9.5], [0.0, 1.0], 2.0).expect("a reading");
        assert!(
            (width - (bottom - top)).abs() < 0.05,
            "{top}..{bottom}: {width}"
        );
        let middle = 9.5 + offset;
        assert!(
            (middle - (top + bottom) / 2.0).abs() < 0.05,
            "{top}..{bottom}: {middle}"
        );
    }
}
