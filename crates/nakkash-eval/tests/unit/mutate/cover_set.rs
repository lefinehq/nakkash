//! Unit tests for `src/mutate/cover_set.rs`: the cover set runs every
//! function any frame ran, under any condition or phase, and takes cheap
//! frames before dear ones that run no more.

use std::collections::BTreeSet;

use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::cover::store::Phases;
use crate::profile::table::{Executed, FnId};

/// A frame's coverage: under each condition, what it ran before and while
/// drawing.
fn covered(index: usize, conditions: &[(&[u32], &[u32])]) -> FrameCoverage {
    let executed = |ids: &[u32]| Executed(ids.iter().map(|id| (FnId(*id), 1)).collect());
    FrameCoverage {
        index,
        conditions: (conditions.iter())
            .map(|(prepare, draw)| Phases {
                prepare: executed(prepare),
                draw: executed(draw),
            })
            .collect(),
    }
}

/// One sample `m001` whose frames ran `sets` (drawing, one condition) and
/// cost `costs`.
fn sample(sets: &[Vec<u32>], costs: &[f64]) -> (BTreeMap<String, Vec<FrameCoverage>>, Costs) {
    let frames = (sets.iter().enumerate())
        .map(|(at, set)| covered(at, &[(&[], set)]))
        .collect();
    (
        BTreeMap::from([("m001".to_owned(), frames)]),
        BTreeMap::from([("m001".to_owned(), costs.to_vec())]),
    )
}

/// The functions `picked` ran in `coverage`.
fn union_of(
    coverage: &BTreeMap<String, Vec<FrameCoverage>>,
    picked: &[FrameRef],
) -> BTreeSet<FnId> {
    (picked.iter())
        .flat_map(|at| coverage[&at.sample][at.index].executed().0)
        .map(|(id, _)| id)
        .collect()
}

/// Every function any frame of `coverage` ran.
fn every(coverage: &BTreeMap<String, Vec<FrameCoverage>>) -> BTreeSet<FnId> {
    (coverage.values().flatten())
        .flat_map(|frame| frame.executed().0)
        .map(|(id, _)| id)
        .collect()
}

/// The indices of `picked`, sorted.
fn indices(picked: &[FrameRef]) -> Vec<usize> {
    let mut indices: Vec<usize> = picked.iter().map(|at| at.index).collect();
    indices.sort_unstable();
    indices
}

#[test]
fn the_cover_set_covers_every_function() {
    // Two samples; functions run only at one condition, only before
    // drawing, or by one frame alone all count.
    let coverage = BTreeMap::from([
        (
            "m001".to_owned(),
            vec![
                covered(0, &[(&[], &[1, 2]), (&[], &[])]),
                covered(1, &[(&[], &[]), (&[], &[3])]),
                covered(2, &[(&[4], &[]), (&[4], &[1])]),
            ],
        ),
        (
            "m002".to_owned(),
            vec![
                covered(0, &[(&[], &[]), (&[], &[])]),
                covered(1, &[(&[], &[5, 1]), (&[], &[])]),
            ],
        ),
    ]);
    let costs = BTreeMap::from([
        ("m001".to_owned(), vec![1.0, 1.0, 1.0]),
        ("m002".to_owned(), vec![1.0, 1.0]),
    ]);
    let picked = pick(&coverage, &costs);
    assert_eq!(union_of(&coverage, &picked), every(&coverage));
    assert_eq!(every(&coverage).len(), 5);
    // A frame that ran nothing is never a probe; none is taken twice.
    assert!(!picked.contains(&FrameRef {
        sample: "m002".to_owned(),
        index: 0
    }));
    let unique: BTreeSet<&FrameRef> = picked.iter().collect();
    assert_eq!(unique.len(), picked.len());
}

#[rstest]
// Two cheap frames run what one dear frame runs.
#[case(vec![vec![1, 2, 3], vec![1, 2], vec![3]], &[10.0, 1.0, 1.0], &[1, 2])]
// Two frames run the same: the cheaper.
#[case(vec![vec![1, 2], vec![1, 2]], &[5.0, 2.0], &[1])]
// The dear frame alone runs function 4: it is taken for it alone.
#[case(vec![vec![1, 2, 3, 4], vec![1, 2, 3]], &[100.0, 1.0], &[0, 1])]
// Equal costs and sets: the first.
#[case(vec![vec![7], vec![7]], &[1.0, 1.0], &[0])]
// A cost not known weighs as far dearer than any known.
#[case(vec![vec![1], vec![1]], &[f64::NAN, 50.0], &[1])]
fn the_cover_set_prefers_cheap_frames(
    #[case] sets: Vec<Vec<u32>>,
    #[case] costs: &[f64],
    #[case] expected: &[usize],
) {
    let (coverage, costs) = sample(&sets, costs);
    let picked = pick(&coverage, &costs);
    assert_eq!(indices(&picked), expected);
    assert_eq!(union_of(&coverage, &picked), every(&coverage));
}

proptest! {
    /// For any coverage and costs, the cover set's functions are every
    /// function any frame ran, and each of its frames adds one, in the
    /// order picked.
    #[test]
    fn the_cover_set_is_the_union_of_every_frame(
        samples in prop::collection::vec(
            prop::collection::vec(
                (prop::collection::btree_set(0u32..24, 0..6), 0.0f64..50.0),
                0..6,
            ),
            1..4,
        )
    ) {
        let mut coverage = BTreeMap::new();
        let mut costs = Costs::new();
        for (at, frames) in samples.iter().enumerate() {
            let id = format!("m{at:03}");
            let covered_frames = (frames.iter().enumerate())
                .map(|(index, (set, _))| {
                    let set: Vec<u32> = set.iter().copied().collect();
                    covered(index, &[(&[], &set)])
                })
                .collect();
            coverage.insert(id.clone(), covered_frames);
            costs.insert(id, frames.iter().map(|(_, cost)| *cost).collect());
        }
        let picked = pick(&coverage, &costs);
        prop_assert_eq!(union_of(&coverage, &picked), every(&coverage));
        let mut seen = BTreeSet::new();
        for at in &picked {
            let ran = union_of(&coverage, std::slice::from_ref(at));
            prop_assert!(!ran.is_subset(&seen), "{at:?} adds nothing");
            seen.extend(ran);
        }
    }
}
