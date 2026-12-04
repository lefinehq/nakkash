//! Unit tests for `src/planar.rs`: every boundary shared, every loop closed.

use proptest::prelude::*;

use super::*;

/// The lattice point a side starts from, as its loop runs.
fn start(map: &Map, side: Side) -> [i32; 2] {
    let points = &map.edges[side.edge as usize].points;
    if side.reversed {
        points[points.len() - 1]
    } else {
        points[0]
    }
}

/// Where it ends.
fn end(map: &Map, side: Side) -> [i32; 2] {
    let points = &map.edges[side.edge as usize].points;
    if side.reversed {
        points[0]
    } else {
        points[points.len() - 1]
    }
}

/// Twice the signed area of a face's loops.
fn twice_area(map: &Map, face: &Face) -> i64 {
    let mut twice = 0;
    for ring in &face.loops {
        for side in ring {
            let mut points = map.edges[side.edge as usize].points.clone();
            if side.reversed {
                points.reverse();
            }
            for w in points.windows(2) {
                twice += i64::from(w[0][0]) * i64::from(w[1][1])
                    - i64::from(w[1][0]) * i64::from(w[0][1]);
            }
        }
    }
    twice
}

/// Labels from a small grid of a few classes, made into regions.
fn labels() -> impl Strategy<Value = Grid<u32>> {
    (1usize..10, 1usize..10).prop_flat_map(|(w, h)| {
        proptest::collection::vec(0u16..3, w * h).prop_map(move |cells| {
            let class = Grid {
                width: w,
                height: h,
                cells,
            };
            crate::regions::label(&class).label
        })
    })
}

proptest! {
    #[test]
    fn every_boundary_is_shared_and_every_loop_closes(label in labels()) {
        let map = build(&label, |_| true);
        let mut uses = vec![(0, 0); map.edges.len()];
        for face in &map.faces {
            for ring in &face.loops {
                for (i, side) in ring.iter().enumerate() {
                    let next = ring[(i + 1) % ring.len()];
                    prop_assert_eq!(end(&map, *side), start(&map, next));
                    let edge = &map.edges[side.edge as usize];
                    let (left, right) = if side.reversed { (edge.right, edge.left) } else { (edge.left, edge.right) };
                    prop_assert_eq!(left, face.label);
                    prop_assert_ne!(right, face.label);
                    match side.reversed {
                        false => uses[side.edge as usize].0 += 1,
                        true => uses[side.edge as usize].1 += 1,
                    }
                }
            }
            // Outer loops and holes run opposite ways: what they enclose is
            // the face's pixels, counted on the lattice.
            let pixels = label.cells.iter().filter(|l| **l == face.label).count() as i64;
            prop_assert_eq!(twice_area(&map, face).abs(), 2 * pixels);
        }
        for (i, edge) in map.edges.iter().enumerate() {
            // Each edge once each way, or once where the other side is outside.
            let expected = if edge.right == OUTSIDE { (1, 0) } else { (1, 1) };
            prop_assert_eq!(uses[i], expected, "edge {}", i);
        }
    }
}

#[test]
fn a_face_left_out_is_only_a_neighbour() {
    let class = Grid {
        width: 3,
        height: 3,
        cells: vec![0u16, 0, 0, 0, 1, 0, 0, 0, 0],
    };
    let label = crate::regions::label(&class).label;
    let map = build(&label, |l| l == 1);
    assert_eq!(map.faces.len(), 1);
    assert_eq!(map.edges.len(), 1, "one island");
    assert!(map.edges[0].closed);
    assert_eq!(map.edges[0].points.len(), 5);
}
