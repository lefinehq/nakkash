//! Unit tests for `src/distance.rs`: the transforms against brute force.

use proptest::prelude::*;

use super::*;

/// A small grid of booleans.
fn grid() -> impl Strategy<Value = Grid<bool>> {
    (1usize..12, 1usize..12).prop_flat_map(|(w, h)| {
        proptest::collection::vec(proptest::bool::weighted(0.15), w * h).prop_map(move |cells| {
            Grid {
                width: w,
                height: h,
                cells,
            }
        })
    })
}

fn squared(a: usize, b: usize, width: usize) -> f32 {
    let (ax, ay, bx, by) = (a % width, a / width, b % width, b / width);
    let (dx, dy) = (ax as f32 - bx as f32, ay as f32 - by as f32);
    dx * dx + dy * dy
}

proptest! {
    #[test]
    fn nearest_is_exact(features in grid()) {
        let found = nearest(&features);
        let sites: Vec<usize> = (0..features.cells.len()).filter(|&i| features.cells[i]).collect();
        for p in 0..features.cells.len() {
            let best = sites.iter().map(|&s| squared(p, s, features.width)).fold(f32::INFINITY, f32::min);
            prop_assert_eq!(found.distance_squared.cells[p], best);
            match sites.is_empty() {
                true => prop_assert_eq!(found.index.cells[p], u32::MAX),
                false => {
                    let at = found.index.cells[p] as usize;
                    prop_assert!(features.cells[at]);
                    prop_assert_eq!(squared(p, at, features.width), best);
                }
            }
        }
    }

    #[test]
    fn discs_cover_what_brute_force_covers(features in grid(), radius in 0.5f32..4.0) {
        let discs = features.map(|is| is.then_some(radius * radius));
        let covered = covered_by_discs(&discs);
        for p in 0..features.cells.len() {
            let inside = (0..features.cells.len())
                .any(|q| features.cells[q] && squared(p, q, features.width) < radius * radius);
            prop_assert_eq!(covered.cells[p], inside);
        }
    }
}
