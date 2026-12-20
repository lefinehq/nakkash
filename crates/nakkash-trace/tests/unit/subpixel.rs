//! Unit tests for `src/subpixel.rs`: edges read from the antialiasing.

use super::*;

/// White above row 4, black from row 5 down, and row 4 grey at `level`:
/// black covering `1 − level / 255` of it.
fn edge_with(level: u8) -> Grid<[u8; 3]> {
    Grid::from_fn(8, 10, |_, y| match y {
        0..4 => [255, 255, 255],
        4 => [level, level, level],
        _ => [0, 0, 0],
    })
}

/// The boundary between rows 4 and 5 run east, white (row 4 is white's)
/// on its left, black on its right.
fn placed(rgb: &Grid<[u8; 3]>) -> Vec<Point> {
    let points: Vec<[i32; 2]> = (0..=8).map(|x| [x, 5]).collect();
    place(&points, false, rgb, |left, right| {
        let colour = |p: [i32; 2]| {
            if p[1] <= 4 {
                [255, 255, 255]
            } else {
                [0, 0, 0]
            }
        };
        Some((colour(left), colour(right)))
    })
}

#[test]
fn a_half_covered_row_moves_the_edge_half_a_pixel() {
    let points = placed(&edge_with(128));
    // Row 4 is half black: the edge is half a pixel up into it.
    for p in &points[1..8] {
        assert!((p[1] - 4.5).abs() < 0.01, "{p:?}");
    }
    assert_eq!(points[0], [0.0, 5.0], "the ends stay");
    assert_eq!(points[8], [8.0, 5.0]);
}

#[test]
fn clean_pixels_leave_the_edge_on_the_crack() {
    for p in placed(&edge_with(255)) {
        assert_eq!(p[1], 5.0);
    }
}

#[test]
fn a_third_colour_says_nothing() {
    let mut rgb = edge_with(128);
    for x in 0..8 {
        rgb.cells[4 * 8 + x] = [200, 30, 30];
    }
    for p in placed(&rgb) {
        assert_eq!(p[1], 5.0);
    }
}
