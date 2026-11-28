//! Unit tests for `src/run/assemble.rs`: a frame of a plan that no source
//! vouches for refuses the list, and an assembly that measured a sample
//! the candidate did not prepare is refused.

use nakkash_engine::record::{FramePlan, Identities, PlanSchema, PlannedFrame, RunSchema, Schema};

use super::*;

/// The machine.
fn platform() -> Platform {
    Platform {
        target: "aarch64-macos".to_owned(),
        simd: "neon".to_owned(),
        system: Some("macOS".to_owned()),
        codegen: Some(Hex128(1)),
    }
}

/// A clean build.
fn build() -> Build {
    Build {
        commit: Some("c0ffee".to_owned()),
        tree: None,
        profile: "release".to_owned(),
    }
}

/// A plan of `m001` with two frames.
fn plans() -> BTreeMap<String, Prepared> {
    let frame = |index: usize| PlannedFrame {
        index,
        file: format!("f{index}.png"),
        time: 0.0,
        identities: Identities {
            ours: Hex128(1),
            bare: Hex128(2),
            shown: None,
        },
    };
    let plan = FramePlan {
        schema: PlanSchema::V1,
        sample: "m001".to_owned(),
        platform: platform(),
        build: build(),
        entry: Hex128(7),
        scene: Hex128(8),
        replay: Hex128(9),
        frames: vec![frame(0), frame(1)],
    };
    BTreeMap::from([("m001".to_owned(), Prepared::Plan(Box::new(plan)))])
}

#[test]
fn a_frame_no_source_vouches_for_refuses_the_list() {
    let record = SampleRecord {
        schema: Schema::V1,
        sample: "m001".to_owned(),
        platform: platform(),
        build: build(),
        entry: Hex128(7),
        scene: Hex128(8),
        replay: Hex128(9),
        frames: Vec::new(),
    };
    let records = BTreeMap::from([("m001".to_owned(), record)]);
    let pins = BTreeMap::from([("m001".to_owned(), Hex128(3))]);
    // Frame 1 is affected, and no job drew it.
    let reasons = BTreeMap::from([("m001".to_owned(), vec![Reason::Unaffected, Reason::Global])]);
    let error = reuse_list(
        &platform(),
        Path::new("R"),
        &pins,
        &records,
        &plans(),
        &reasons,
        &[],
    )
    .unwrap_err();
    assert!(
        error
            .message
            .contains("frame 1 is vouched for by 0 sources"),
        "{error}"
    );
}

#[test]
fn an_assembly_of_a_sample_not_prepared_is_refused() {
    let mut samples = BTreeMap::from([(
        "m001".to_owned(),
        SampleRun::Measured {
            entry: Hex128(7),
            frames: Vec::new(),
        },
    )]);
    samples.insert(
        "m009".to_owned(),
        SampleRun::Failed {
            kind: Kind::Io,
            message: "x".to_owned(),
        },
    );
    let run = FidelityRun {
        schema: RunSchema::V1,
        platform: platform(),
        build: build(),
        threads: 4,
        samples,
    };
    let reasons = BTreeMap::new();
    // Two frames planned, none measured.
    let error = check(
        Path::new("f.json"),
        &run,
        &build(),
        &plans(),
        &BTreeMap::new(),
        &reasons,
    )
    .unwrap_err();
    assert!(error.message.contains("measured 0 frames"), "{error}");
    let other = Build {
        commit: Some("0ther".to_owned()),
        ..build()
    };
    let error = check(
        Path::new("f.json"),
        &run,
        &other,
        &plans(),
        &BTreeMap::new(),
        &reasons,
    )
    .unwrap_err();
    assert!(error.message.contains("another build"), "{error}");
}
