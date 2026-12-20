use kurbo::{BezPath, PathEl, Point};

use super::zigzag;

#[test]
fn corner_zigzag_alternates_peaks_along_a_line() {
    let mut path = BezPath::new();
    path.move_to(Point::new(0.0, 0.0));
    path.line_to(Point::new(100.0, 0.0));
    let out = zigzag(&path, 10.0, 3, false);
    let pts: Vec<Point> = out
        .elements()
        .iter()
        .filter_map(|el| match *el {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => Some(p),
            _ => None,
        })
        .collect();
    assert_eq!(pts.len(), 5);
    assert!((pts[0].x - 0.0).abs() < 1e-6 && (pts[0].y - 10.0).abs() < 1e-6);
    assert!((pts[1].x - 25.0).abs() < 1e-6 && (pts[1].y + 10.0).abs() < 1e-6);
    assert!((pts[2].x - 50.0).abs() < 1e-6 && (pts[2].y - 10.0).abs() < 1e-6);
    assert!((pts[3].x - 75.0).abs() < 1e-6 && (pts[3].y + 10.0).abs() < 1e-6);
    assert!((pts[4].x - 100.0).abs() < 1e-6 && (pts[4].y - 10.0).abs() < 1e-6);
}

#[test]
fn smooth_zigzag_emits_cubic_curves_and_closes_closed_subpaths() {
    let mut path = BezPath::new();
    path.move_to(Point::new(0.0, 0.0));
    path.line_to(Point::new(100.0, 0.0));
    path.line_to(Point::new(100.0, 100.0));
    path.close_path();
    let out = zigzag(&path, 8.0, 2, true);
    let curves = out
        .elements()
        .iter()
        .filter(|el| matches!(el, PathEl::CurveTo(..)))
        .count();
    assert_eq!(curves, 9);
    assert!(matches!(out.elements().last(), Some(PathEl::ClosePath)));
}

#[test]
fn zigzag_spaces_ridges_by_arc_length_on_zero_handle_cubics() {
    let mut path = BezPath::new();
    path.move_to(Point::new(0.0, 0.0));
    path.curve_to(
        Point::new(0.0, 0.0),
        Point::new(100.0, 0.0),
        Point::new(100.0, 0.0),
    );
    let out = zigzag(&path, 10.0, 3, false);
    let pts: Vec<Point> = out
        .elements()
        .iter()
        .filter_map(|el| match *el {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => Some(p),
            _ => None,
        })
        .collect();
    assert_eq!(pts.len(), 5);
    for (i, expected_x) in [0.0, 25.0, 50.0, 75.0, 100.0].iter().enumerate() {
        assert!(
            (pts[i].x - expected_x).abs() < 1e-2,
            "pt[{i}] = {:?}",
            pts[i]
        );
    }
}
