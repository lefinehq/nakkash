//! Unit tests for `src/to_layer.rs` ([D395]).

use vello_cpu::kurbo::{Affine, Point, Rect};

use super::ToLayer;

#[test]
fn axis_aligned_inversion_is_invariant_under_integer_translation() {
    for [sx, sy] in [[-0.44, 1.0], [1.0, -0.44], [-0.44, 0.3], [0.1, 0.7]] {
        let tx = 157.0 - sx * 156.5;
        let ty = 114.5;
        let base = ToLayer::of(Affine::new([sx, 0.0, 0.0, sy, tx, ty]));
        let shifted = ToLayer::of(Affine::new([sx, 0.0, 0.0, sy, tx + 3.0, ty + 2.0]));
        assert!(base.upright());
        assert!(shifted.upright());
        assert!(base.is_finite());
        assert!(shifted.is_finite());
        for y in [113, 114, 115, 116] {
            for x in [0, 10, 156, 157, 312] {
                assert_eq!(
                    base.pixel(x, y),
                    shifted.pixel(x + 3, y + 2),
                    "scale ({sx}, {sy}) at ({x}, {y})"
                );
            }
        }
    }
    // The exact regression case from 7b7292af6ef1: unscaled Y at the layer's
    // top edge lands on 0.0 (never -1.42e-14) regardless of X's scale.
    let back = ToLayer::of(Affine::new([
        -0.44,
        0.0,
        0.0,
        1.0,
        157.0 + 0.44 * 156.5,
        114.5,
    ]));
    assert_eq!(back.pixel(157, 114).y, 0.0);
    assert_eq!(back.pixel(157, 115).y, 1.0);
}

#[test]
fn quarter_turn_swap_maps_axes_independently_and_stays_translation_invariant() {
    let base_t = Affine::new([0.0, 1.0, -0.44, 0.0, 114.5, 157.0]);
    let shifted_t = Affine::translate((3.0, 2.0)) * base_t;
    let base = ToLayer::of(base_t);
    let shifted = ToLayer::of(shifted_t);
    assert!(!base.upright());
    assert!(base.is_finite());
    assert_eq!(base.linear(), [0.0, 1.0 / -0.44, 1.0, 0.0]);
    assert_eq!(base.pixel(114, 157).x, 0.5);
    assert_eq!(base.pixel(114, 157).y, 0.0);
    for y in [156, 157, 158] {
        for x in [113, 114, 115] {
            assert_eq!(base.pixel(x, y), shifted.pixel(x + 3, y + 2));
        }
    }
    let aff = base.affine();
    for p in [Point::new(0.5, 0.5), Point::new(114.5, 157.5)] {
        let got = aff * p;
        let want = base.point(p);
        assert!((got.x - want.x).abs() < 1e-12);
        assert!((got.y - want.y).abs() < 1e-12);
    }
}

#[test]
fn column_and_row_sum_to_point_exactly() {
    let cases = [
        Affine::new([-0.44, 0.0, 0.0, 1.0, 225.86, 114.5]),
        Affine::new([0.0, 1.0, -0.44, 0.0, 114.5, 157.0]),
        Affine::translate((14.25, -6.5))
            * Affine::rotate_about(0.37, Point::new(90.0, 60.0))
            * Affine::scale_non_uniform(0.43, 1.17),
    ];
    for t in cases {
        let back = ToLayer::of(t);
        for (x, y) in [(0.5, 0.5), (156.5, 114.5), (313.5, 229.5)] {
            let col = back.column(x);
            let row = back.row(y);
            let p = back.point(Point::new(x, y));
            assert_eq!(col[0] + row[0], p.x);
            assert_eq!(col[1] + row[1], p.y);
        }
    }
}

#[test]
fn non_finite_and_singular_transforms_report_not_finite() {
    let cases = [
        Affine::new([0.0, 0.0, 0.0, 1.0, 0.0, 0.0]),
        Affine::new([1.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        Affine::new([0.0, 0.0, 0.0, 0.0, 1.0, 2.0]),
        Affine::new([1.0, 2.0, 2.0, 4.0, 0.0, 0.0]),
        Affine::new([0.0, 1.0, 0.0, 0.0, 0.0, 0.0]),
        Affine::new([f64::INFINITY, 0.0, 0.0, 1.0, 0.0, 0.0]),
        Affine::new([1.0, 0.0, 0.0, f64::NEG_INFINITY, 0.0, 0.0]),
        Affine::new([0.0, f64::INFINITY, 1.0, 0.0, 0.0, 0.0]),
        Affine::new([1.0, 0.0, 0.0, 1.0, f64::NAN, 0.0]),
        Affine::new([1.0, 0.0, 0.0, 1.0, 0.0, f64::INFINITY]),
    ];
    for t in cases {
        assert!(!ToLayer::of(t).is_finite(), "expected not finite: {t:?}");
    }
}

#[test]
fn bounding_box_matches_transformed_corners() {
    let rect = Rect::new(10.0, 20.0, 50.0, 80.0);
    for t in [
        Affine::new([-0.44, 0.0, 0.0, 1.0, 100.0, 40.0]),
        Affine::new([0.0, 2.0, -0.5, 0.0, 12.0, -30.0]),
        Affine::translate((14.0, -6.0)) * Affine::rotate(0.45) * Affine::scale(0.8),
    ] {
        let back = ToLayer::of(t);
        let got = back.bounding_box(rect);
        let pts = [
            (rect.x0, rect.y0),
            (rect.x1, rect.y0),
            (rect.x0, rect.y1),
            (rect.x1, rect.y1),
        ]
        .map(|(x, y)| back.point(Point::new(x, y)));
        let want = pts
            .into_iter()
            .fold(Rect::from_points(pts[0], pts[0]), |acc, pt| {
                acc.union_pt(pt)
            });
        assert_eq!(got, want);
    }
}
