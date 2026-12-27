use kurbo::{BezPath, PathEl, Point};

use super::{Center, bloat};

/// Every coordinate of `path`, in order.
fn numbers(path: &BezPath) -> Vec<f64> {
    path.elements()
        .iter()
        .flat_map(|el| match *el {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => vec![p],
            PathEl::QuadTo(a, p) => vec![a, p],
            PathEl::CurveTo(a, b, p) => vec![a, b, p],
            PathEl::ClosePath => vec![],
        })
        .flat_map(|p| [p.x, p.y])
        .collect()
}

fn assert_near(path: &BezPath, expected: &[f64]) {
    let found = numbers(path);
    assert_eq!(found.len(), expected.len(), "{path:?}");
    for (found, expected) in found.iter().zip(expected) {
        assert!((found - expected).abs() < 1e-9, "{path:?}");
    }
}

/// A square of 200 px about [10, 20], its last side written or left to the
/// closing.
fn square(written: bool) -> BezPath {
    let mut path = BezPath::new();
    path.move_to((-90.0, -80.0));
    path.line_to((110.0, -80.0));
    path.line_to((110.0, 120.0));
    path.line_to((-90.0, 120.0));
    if written {
        path.line_to((-90.0, -80.0));
    }
    path.close_path();
    path
}

#[test]
fn the_sides_of_a_square_swell_as_its_corners_move_in() {
    let expected = [
        -40.0, -30.0, // The first corner, half its way to the middle.
        -140.0, -130.0, 160.0, -130.0, 60.0, -30.0, //
        160.0, -130.0, 160.0, 170.0, 60.0, 70.0, //
        160.0, 170.0, -140.0, 170.0, -40.0, 70.0, //
        -140.0, 170.0, -140.0, -130.0, -40.0, -30.0,
    ];
    for written in [true, false] {
        let out = bloat(&square(written), 0.5, Center::Box);
        assert_near(&out, &expected);
        assert_eq!(out.elements().last(), Some(&PathEl::ClosePath));
    }
}

#[test]
fn a_negative_amount_moves_the_corners_out_and_the_handles_in() {
    let out = bloat(&square(true), -0.5, Center::Box);
    assert_near(
        &out,
        &[
            -140.0, -130.0, //
            -40.0, -30.0, 60.0, -30.0, 160.0, -130.0, //
            60.0, -30.0, 60.0, 70.0, 160.0, 170.0, //
            60.0, 70.0, -40.0, 70.0, -140.0, 170.0, //
            -40.0, 70.0, -40.0, -30.0, -140.0, -130.0,
        ],
    );
}

#[test]
fn an_open_outline_counts_both_its_ends() {
    let mut path = BezPath::new();
    path.move_to((0.0, 0.0));
    path.line_to((100.0, 0.0));
    let out = bloat(&path, 0.2, Center::Box);
    // The middle is [50, 0].
    assert_near(&out, &[10.0, 0.0, -10.0, 0.0, 110.0, 0.0, 90.0, 0.0]);
}

#[test]
fn each_subpath_moves_about_its_own_middle() {
    let mut two = square(true);
    let mut far = square(true);
    far.apply_affine(kurbo::Affine::translate((1000.0, 0.0)));
    two.extend(far.elements().iter().copied());
    let out = numbers(&bloat(&two, 0.5, Center::Box));
    let (first, second) = out.split_at(out.len() / 2);
    for (first, second) in first.chunks(2).zip(second.chunks(2)) {
        assert!((first[0] + 1000.0 - second[0]).abs() < 1e-9);
        assert!((first[1] - second[1]).abs() < 1e-9);
    }
}

#[test]
fn a_quadratic_side_bloats_as_the_cubic_it_is() {
    let (from, handle, to) = (
        Point::new(0.0, 0.0),
        Point::new(50.0, 90.0),
        Point::new(100.0, 0.0),
    );
    let mut quad = BezPath::new();
    quad.move_to(from);
    quad.quad_to(handle, to);
    let raised = kurbo::QuadBez::new(from, handle, to).raise();
    let mut cubic = BezPath::new();
    cubic.move_to(from);
    cubic.curve_to(raised.p1, raised.p2, raised.p3);
    assert_near(
        &bloat(&quad, 0.3, Center::Box),
        &numbers(&bloat(&cubic, 0.3, Center::Box)),
    );
}

#[test]
fn an_outline_of_nothing_stays_nothing() {
    assert!(
        bloat(&BezPath::new(), 0.5, Center::Box)
            .elements()
            .is_empty()
    );
}

#[test]
fn a_middle_is_that_of_the_box_or_the_mean_of_the_points() {
    let mut path = BezPath::new();
    path.move_to((0.0, 0.0));
    path.line_to((90.0, 0.0));
    path.line_to((90.0, 60.0));
    path.close_path();
    for (center, middle) in [(Center::Box, [45.0, 30.0]), (Center::Mean, [60.0, 20.0])] {
        let out = numbers(&bloat(&path, 1.0, center));
        assert!((out[0] - middle[0]).abs() < 1e-9 && (out[1] - middle[1]).abs() < 1e-9);
    }
}
