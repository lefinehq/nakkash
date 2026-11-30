//! Replays every case under `tests/cases/` ([D103]): an `open` case must
//! still reproduce (its predicate holds with its signature), a `fixed` one
//! must not. A case is a folder of `case.json` and `scene.json` that
//! `nakkash reduce` or `nakkash fuzz` wrote; fixing the bug it names is
//! flipping its status in the same change.
//!
//! Probes run in this process, so a case's crash must unwind; a case of two
//! builds names binaries no checkout has and is read, not replayed.
//!
//! [D103]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and-found-by-scenes-generated-from-the-formats-tables-and-judged-by-metamorphic-relations

use std::path::{Path, PathBuf};

use nakkash_fuzz::case::{self, Folder, Status};
use nakkash_fuzz::exec::Runner;
use nakkash_fuzz::oracle::Oracle;
use nakkash_fuzz::predicate::{Candidate, Predicate, Spec, Verdict};

/// The folder of cases.
fn cases() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cases")
}

/// A case's predicate, its files read from its folder.
fn oracle(folder: &Folder) -> Oracle {
    let spec = match &folder.case.predicate {
        Spec::Region { frame, rect, max } => Spec::Region {
            frame: folder.path.join(frame),
            rect: *rect,
            max: *max,
        },
        other => other.clone(),
    };
    let work = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cases");
    Oracle {
        spec,
        runner: Runner::InProcess,
        path: folder.path.join(case::SCENE),
        work,
    }
}

/// What an optimised build alone replays, as a debug build sees another
/// signature.
#[derive(Debug, Clone, Copy)]
enum ReleaseOnly {
    /// Every case of this relation.
    Relation(&'static str),
    /// The case in this folder.
    Case(&'static str),
}

/// The cases only an optimised build replays, each with why:
/// - `quality`: its `fast` frames are within the rule in a debug build and
///   past it in a release one, and why is part of what the cases name.
/// - `crash-linesweeper-exclude-4092`: a debug build stops at the path
///   boolean dependency's debug assertion on the same curve, before the
///   unwrap a release build panics at.
const RELEASE_ONLY: [ReleaseOnly; 2] = [
    ReleaseOnly::Relation("quality"),
    ReleaseOnly::Case("crash-linesweeper-exclude-4092"),
];

/// Whether the case in `dir`, of `predicate`, is replayed only by an
/// optimised build.
fn release_only(dir: &Path, predicate: &Spec) -> bool {
    let named = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    cfg!(debug_assertions)
        && RELEASE_ONLY.iter().any(|only| match (only, predicate) {
            (ReleaseOnly::Relation(relation), Spec::Relation { name }) => relation == name,
            (ReleaseOnly::Case(case), _) => *case == named,
            (ReleaseOnly::Relation(_), _) => false,
        })
}

#[test]
fn every_case_replays_as_its_status_says() {
    let mut replayed = Vec::new();
    for dir in case::folders(&cases()).unwrap() {
        let folder = case::read(&dir).unwrap();
        if matches!(folder.case.predicate, Spec::Builds { .. })
            || release_only(&dir, &folder.case.predicate)
        {
            continue;
        }
        let verdict = oracle(&folder).test(Candidate {
            scene: &folder.scene,
            frames: &folder.case.frames,
        });
        let reproduces = verdict == Verdict::Holds(folder.case.signature.clone());
        let expected = folder.case.status == Status::Open;
        assert_eq!(
            reproduces,
            expected,
            "{}: the case is {} but its predicate gives {verdict:?}",
            dir.display(),
            folder.case.status
        );
        replayed.push(dir);
    }
    assert!(!replayed.is_empty(), "no case under {}", cases().display());
}
