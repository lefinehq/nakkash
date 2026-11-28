//! Unit tests for `src/select/frames.rs`: a frame is affected by any
//! condition that ran an affected function, under the policy's phases; a
//! frame's identities or its sample's place select it without code; and
//! the selection only grows with what is affected.

use std::collections::BTreeMap;

use nakkash_engine::record::{Hex128, PlanSchema, PlannedFrame, Schema};
use proptest::prelude::*;

use super::*;
use crate::cover::store::Phases;
use crate::cover::tests::{platform, recorded};
use crate::profile::table::Executed;

/// The base record of sample `id` (number `number`) with `count` frames.
fn record(id: &str, number: u8, count: usize) -> SampleRecord {
    SampleRecord {
        schema: Schema::V1,
        sample: id.to_owned(),
        platform: platform(1),
        build: nakkash_engine::record::Build {
            commit: Some("c".to_owned()),
            tree: None,
            profile: "release".to_owned(),
        },
        entry: Hex128(u128::from(number)),
        scene: Hex128(2),
        replay: Hex128(3),
        frames: (0..count).map(|i| recorded(number, i)).collect(),
    }
}

/// The candidate's plan that draws what `record` drew.
fn plan(record: &SampleRecord) -> FramePlan {
    FramePlan {
        schema: PlanSchema::V1,
        sample: record.sample.clone(),
        platform: record.platform.clone(),
        build: record.build.clone(),
        entry: record.entry,
        scene: record.scene,
        replay: record.replay,
        frames: (record.frames.iter())
            .map(|frame| PlannedFrame {
                index: frame.index,
                file: frame.file.clone(),
                time: frame.time,
                identities: frame.identities(),
            })
            .collect(),
    }
}

/// A frame's coverage: under each condition, what it ran before and while
/// drawing.
fn covered(index: usize, conditions: Vec<(Vec<u32>, Vec<u32>)>) -> FrameCoverage {
    let executed = |ids: &[u32]| Executed(ids.iter().map(|id| (FnId(*id), 1)).collect());
    FrameCoverage {
        index,
        conditions: (conditions.iter())
            .map(|(prepare, draw)| Phases {
                prepare: executed(prepare.as_slice()),
                draw: executed(draw.as_slice()),
            })
            .collect(),
    }
}

/// A base record, its coverage and the candidate's plans, by sample.
type Inputs = (
    BTreeMap<String, SampleRecord>,
    BTreeMap<String, Vec<FrameCoverage>>,
    BTreeMap<String, FramePlan>,
);

/// One sample `m001` of three frames: frame 0 runs fn 1 at one thread,
/// frame 1 runs fn 2 only at the production count, frame 2 runs fn 3 only
/// before drawing.
fn inputs() -> Inputs {
    let record = record("m001", 1, 3);
    let plans = BTreeMap::from([("m001".to_owned(), plan(&record))]);
    let coverage = BTreeMap::from([(
        "m001".to_owned(),
        vec![
            covered(0, vec![(vec![], vec![1]), (vec![], vec![])]),
            covered(1, vec![(vec![], vec![]), (vec![], vec![2])]),
            covered(2, vec![(vec![3], vec![]), (vec![3], vec![])]),
        ],
    )]);
    (
        BTreeMap::from([("m001".to_owned(), record)]),
        coverage,
        plans,
    )
}

/// The reasons of `m001`'s frames under the policy and the other.
fn reasons(frames: &Frames) -> Vec<(Reason, Reason)> {
    frames["m001"]
        .iter()
        .map(|f| (f.reason.clone(), f.other.clone()))
        .collect()
}

/// Affected functions `ids`.
fn functions(ids: &[u32]) -> Affected {
    Affected::Functions(ids.iter().map(|id| FnId(*id)).collect())
}

#[test]
fn a_frame_is_affected_by_any_condition_that_ran_the_fn() {
    let (base, coverage, plans) = inputs();
    let frames = select(
        &base,
        &coverage,
        &plans,
        &functions(&[1, 2, 3]),
        Policy::Whole,
    );
    assert_eq!(
        reasons(&frames),
        [
            (Reason::Code(vec![FnId(1)]), Reason::Code(vec![FnId(1)])),
            (Reason::Code(vec![FnId(2)]), Reason::Code(vec![FnId(2)])),
            (Reason::Code(vec![FnId(3)]), Reason::Unaffected),
        ]
    );
}

#[test]
fn identity_change_selects_without_code() {
    let (base, coverage, mut plans) = inputs();
    let planned = plans.get_mut("m001").unwrap();
    planned.frames[1].identities.ours = Hex128(0xbad);
    let frames = select(&base, &coverage, &plans, &functions(&[]), Policy::Whole);
    assert_eq!(
        reasons(&frames),
        [
            (Reason::Unaffected, Reason::Unaffected),
            (Reason::Identity, Reason::Identity),
            (Reason::Unaffected, Reason::Unaffected),
        ]
    );
}

#[rstest::rstest]
#[case::entry(|p: &mut FramePlan| p.entry = Hex128(9))]
#[case::scene(|p: &mut FramePlan| p.scene = Hex128(9))]
#[case::replay(|p: &mut FramePlan| p.replay = Hex128(9))]
#[case::frame_count(|p: &mut FramePlan| { p.frames.pop(); })]
#[case::a_time(|p: &mut FramePlan| p.frames[2].time += 0.5)]
#[case::a_file(|p: &mut FramePlan| p.frames[0].file = "other.png".to_owned())]
fn a_changed_entry_selects_the_whole_sample(#[case] change: fn(&mut FramePlan)) {
    let (base, coverage, mut plans) = inputs();
    change(plans.get_mut("m001").unwrap());
    let frames = select(&base, &coverage, &plans, &functions(&[]), Policy::Whole);
    assert!(!frames["m001"].is_empty());
    assert!(
        frames["m001"]
            .iter()
            .all(|f| f.reason == Reason::Sample && f.other == Reason::Sample)
    );
}

#[test]
fn a_sample_one_side_lacks_is_drawn_whole() {
    let (base, coverage, plans) = inputs();
    let frames = select(
        &base,
        &coverage,
        &BTreeMap::new(),
        &functions(&[]),
        Policy::Whole,
    );
    assert!(frames["m001"].iter().all(|f| f.reason == Reason::Sample));
    let frames = select(
        &BTreeMap::new(),
        &coverage,
        &plans,
        &functions(&[]),
        Policy::Whole,
    );
    assert!(frames["m001"].iter().all(|f| f.reason == Reason::Sample));
}

#[test]
fn plain_and_global_select_every_frame() {
    let (base, coverage, plans) = inputs();
    for (affected, reason) in [
        (Affected::Plain(vec![]), Reason::Plain),
        (Affected::Global(vec![]), Reason::Global),
    ] {
        let frames = select(&base, &coverage, &plans, &affected, Policy::Whole);
        assert!(frames["m001"].iter().all(|f| f.reason == reason));
    }
}

#[test]
fn a_frame_without_coverage_is_affected_by_any_code() {
    let (base, _, plans) = inputs();
    let frames = select(
        &base,
        &BTreeMap::new(),
        &plans,
        &functions(&[7]),
        Policy::Whole,
    );
    assert!(
        frames["m001"]
            .iter()
            .all(|f| f.reason == Reason::Code(vec![FnId(7)]))
    );
    let frames = select(
        &base,
        &BTreeMap::new(),
        &plans,
        &functions(&[]),
        Policy::Whole,
    );
    assert!(
        frames["m001"]
            .iter()
            .all(|f| f.reason == Reason::Unaffected)
    );
}

/// Random coverage of `frames` frames over functions `0..8`, under two
/// conditions.
fn random_coverage(frames: usize) -> impl Strategy<Value = Vec<FrameCoverage>> {
    let ids = || prop::collection::btree_set(0u32..8, 0..4);
    prop::collection::vec((ids(), ids(), ids(), ids()), frames).prop_map(|lists| {
        (lists.into_iter().enumerate())
            .map(|(index, (a, b, c, d))| {
                let executed = |ids: std::collections::BTreeSet<u32>| {
                    Executed(ids.into_iter().map(|id| (FnId(id), 1)).collect())
                };
                FrameCoverage {
                    index,
                    conditions: vec![
                        Phases {
                            prepare: executed(a),
                            draw: executed(b),
                        },
                        Phases {
                            prepare: executed(c),
                            draw: executed(d),
                        },
                    ],
                }
            })
            .collect()
    })
}

proptest! {
    /// Adding affected functions never shrinks the selection, under either
    /// policy.
    #[test]
    fn the_selection_is_monotone(
        coverage in random_coverage(3),
        some in prop::collection::btree_set(0u32..8, 0..4),
        more in prop::collection::btree_set(0u32..8, 0..4),
    ) {
        let (base, _, plans) = inputs();
        let coverage = BTreeMap::from([("m001".to_owned(), coverage)]);
        let fewer = Affected::Functions(some.iter().map(|id| FnId(*id)).collect());
        let all = Affected::Functions(some.union(&more).map(|id| FnId(*id)).collect());
        for policy in [Policy::Whole, Policy::DrawPhase] {
            let before = select(&base, &coverage, &plans, &fewer, policy);
            let after = select(&base, &coverage, &plans, &all, policy);
            for (b, a) in before["m001"].iter().zip(&after["m001"]) {
                prop_assert!(!b.reason.affected() || a.reason.affected());
            }
        }
    }

    /// A frame whose executed set meets a changed function is never
    /// unaffected.
    #[test]
    fn a_frame_running_a_changed_fn_is_never_unaffected(
        coverage in random_coverage(3),
        changed in prop::collection::btree_set(0u32..8, 1..4),
    ) {
        let (base, _, plans) = inputs();
        let affected = Affected::Functions(changed.iter().map(|id| FnId(*id)).collect());
        let by_id = BTreeMap::from([("m001".to_owned(), coverage.clone())]);
        let frames = select(&base, &by_id, &plans, &affected, Policy::Whole);
        for (frame, ran) in frames["m001"].iter().zip(&coverage) {
            let meets = ran.executed().0.iter().any(|(id, _)| changed.contains(&id.0));
            prop_assert!(!meets || frame.reason.affected());
        }
    }
}
