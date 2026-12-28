use super::*;

const FRAME: [f64; 2] = [1920.0, 1080.0];

/// Every shape a wipe has.
fn shapes() -> impl Iterator<Item = Shape> {
    WAYS.iter().filter_map(|(.., way)| match way {
        Way::Wipe(shape) => Some(*shape),
        _ => None,
    })
}

/// How often the outline goes round `at`, its curves as lines.
fn winds(outline: &[Vertex], [x, y]: [f64; 2]) -> bool {
    const STEPS: u32 = 16;
    let mut points = Vec::new();
    for (at, from) in outline.iter().enumerate() {
        let to = &outline[(at + 1) % outline.len()];
        for step in 0..STEPS {
            let t = f64::from(step) / f64::from(STEPS);
            let u = 1.0 - t;
            let on = |axis: usize| {
                let [a, d] = [from.point[axis], to.point[axis]];
                let [b, c] = [a + from.out_tangent[axis], d + to.in_tangent[axis]];
                u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
            };
            points.push([on(0), on(1)]);
        }
    }
    let mut inside = false;
    for (at, [ax, ay]) in points.iter().enumerate() {
        let [bx, by] = points[(at + 1) % points.len()];
        if (*ay > y) != (by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax {
            inside = !inside;
        }
    }
    inside
}

/// The share of the frame inside `shape`, on a grid that meets no edge.
fn covered(shape: Shape, share: f64) -> f64 {
    let outlines = shape.outlines(FRAME, share);
    let (mut inside, mut all) = (0.0, 0.0);
    for column in 0..64 {
        for row in 0..36 {
            let at = [
                (f64::from(column) + 0.47) * 30.0 - 960.0,
                (f64::from(row) + 0.53) * 30.0 - 540.0,
            ];
            all += 1.0;
            if outlines.iter().any(|outline| winds(outline, at)) {
                inside += 1.0;
            }
        }
    }
    inside / all
}

#[test]
fn a_shape_starts_as_nothing_and_ends_as_the_whole_frame() {
    for shape in shapes() {
        assert!(covered(shape, 0.0) < 1e-9, "{shape:?} starts as nothing");
        assert!(covered(shape, 1.0) > 1.0 - 1e-9, "{shape:?} covers all");
        let half = covered(shape, 0.5);
        assert!(
            (0.2..0.8).contains(&half),
            "{shape:?} is on its way: {half}"
        );
    }
}

#[test]
fn a_shape_has_as_many_corners_all_the_way() {
    for shape in shapes() {
        let counts = |share: f64| -> Vec<usize> {
            let outlines = shape.outlines(FRAME, share);
            outlines.iter().map(Vec::len).collect()
        };
        let first = counts(0.0);
        for step in 1..=12 {
            assert_eq!(counts(f64::from(step) / 12.0), first, "{shape:?}");
        }
    }
}

#[test]
fn an_even_shape_is_halfway_between_its_ends_at_half() {
    for shape in shapes().filter(|shape| shape.is_even()) {
        let [start, half, end] = [0.0, 0.5, 1.0].map(|share| shape.outlines(FRAME, share));
        for ((start, half), end) in start.iter().zip(&half).zip(&end) {
            for ((start, half), end) in start.iter().zip(half).zip(end) {
                for axis in 0..2 {
                    let middle = f64::midpoint(start.point[axis], end.point[axis]);
                    assert!((half.point[axis] - middle).abs() < 1e-6, "{shape:?}");
                }
            }
        }
    }
}

#[test]
fn a_way_is_known_by_its_number_or_without_one_by_its_name() {
    assert_eq!(way(Some(100), "Schieben"), Some(Way::Push));
    assert_eq!(way(None, "Push"), Some(Way::Push));
    assert_eq!(way(Some(148), "Push"), None);
    assert_eq!(way(None, "Barn Doors"), None);
}

#[test]
fn what_measures_a_tall_frame() {
    const TALL: [f64; 2] = [1080.0, 1920.0];
    // By its longer side.
    let square = &Shape::Square.outlines(TALL, 0.5)[0];
    assert_eq!(square[0].point, [-480.0, -480.0]);
    // A point of a star of five, as large as takes its sides to the corners.
    let arrow = &Shape::Arrow.outlines(TALL, 0.5)[0];
    let tip = arrow[0].point[1] - ASIDE;
    let tall = 960.0 + 540.0 * 72_f64.to_radians().tan();
    assert!((tip + 0.5 * tall).abs() < 1e-6, "{tip}");
    // Five turns and what is left to the corner at the lower right.
    let spiral = &Shape::Spiral.outlines(TALL, 0.5)[0];
    let out = |vertex: &Vertex| (vertex.point[0] - ASIDE).hypot(vertex.point[1] - ASIDE);
    let apart = 540_f64.hypot(960.0) / (5.0 + 960_f64.atan2(540.0) / TAU);
    // A turn after its start the far edge is half of what is between two
    // arms from the middle, and the near one is there.
    assert!((out(&spiral[8]) - 0.5 * apart).abs() < 1e-6);
    assert!((out(&spiral[16]) - 1.5 * apart).abs() < 1e-6);
}
