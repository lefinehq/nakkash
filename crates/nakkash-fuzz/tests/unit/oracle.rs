use pretty_assertions::assert_eq;
use rstest::rstest;
use serde_json::{Value, json};

use super::{Oracle, crate_file, hide_numbers, panic_signature, stopped};
#[cfg(unix)]
use crate::exec::{Child, Limits};
use crate::exec::{Limit, Run, Runner};
#[cfg(unix)]
use crate::predicate::Compare;
use crate::predicate::{Candidate, Predicate, Signature, Spec, Verdict, Witness};
use crate::probe::{Observed, ObservedSchema, Panic};
use crate::support::scratch;
#[cfg(unix)]
use crate::support::script;

fn scene() -> Value {
    json!({"nakkash": 1, "size": "64x32", "fps": 10, "dur": "3f", "bg": "#808080", "layers": [
        {"id": "sq", "rect": "8x8", "fill": "#FF0000", "position": [8, 8], "anchor": [0, 0]},
        {"id": "title", "text": "Far away words", "font": "Inter Variable 12 400", "fill": "#000000", "position": [400, 10]}
    ]})
}

fn oracle(spec: Spec, name: &str) -> Oracle {
    let work = scratch(name);
    Oracle {
        spec,
        runner: Runner::InProcess,
        path: work.join("scene.json"),
        work,
    }
}

fn test(oracle: &mut Oracle, scene: &Value, frames: &[u32]) -> Verdict {
    oracle.test(Candidate { scene, frames })
}

#[test]
fn a_finding_by_rule_and_layer() {
    let mut on_title = oracle(
        Spec::Finding {
            rule: "offscreen".into(),
            layer: Some("title".into()),
            witness: None,
        },
        "o-find",
    );
    assert_eq!(
        test(&mut on_title, &scene(), &[0]),
        Verdict::Holds(Signature("finding offscreen title".into()))
    );
    let mut on_square = oracle(
        Spec::Finding {
            rule: "offscreen".into(),
            layer: Some("sq".into()),
            witness: None,
        },
        "o-find-2",
    );
    assert_eq!(test(&mut on_square, &scene(), &[0]), Verdict::Fails);
    let mut any = oracle(
        Spec::Finding {
            rule: "offscreen".into(),
            layer: None,
            witness: None,
        },
        "o-find-3",
    );
    assert_eq!(
        test(&mut any, &scene(), &[0]),
        Verdict::Holds(Signature("finding offscreen".into()))
    );
}

#[test]
fn a_scene_that_does_not_open_is_unresolved() {
    let mut find = oracle(
        Spec::Finding {
            rule: "offscreen".into(),
            layer: None,
            witness: None,
        },
        "o-bad",
    );
    let bad = json!({"nakkash": 1, "dur": "1f", "layers": [{"id": "a"}]});
    assert!(matches!(
        test(&mut find, &bad, &[0]),
        Verdict::Unresolved(_)
    ));
}

#[test]
fn thread_counts_that_draw_alike_do_not_hold() {
    let mut threads = oracle(
        Spec::Threads {
            counts: vec![1, 2, 3],
        },
        "o-threads",
    );
    assert_eq!(test(&mut threads, &scene(), &[0, 2]), Verdict::Fails);
}

#[test]
fn a_region_past_its_stored_frame() {
    let dir = scratch("o-region");
    let session = nakkash_engine::Session::open_text("scene.json", scene().to_string()).unwrap();
    std::fs::write(
        dir.join("f.png"),
        session.render(0.0).unwrap().to_png().unwrap(),
    )
    .unwrap();
    let spec = |max| Spec::Region {
        frame: dir.join("f.png"),
        rect: [0, 0, 64, 32],
        max,
    };
    let mut exact = oracle(spec(0), "o-region-a");
    assert_eq!(test(&mut exact, &scene(), &[0]), Verdict::Fails);
    let mut moved = scene();
    moved["layers"][0]["fill"] = json!("#FF0010");
    assert_eq!(
        test(&mut exact, &moved, &[0]),
        Verdict::Holds(Signature("region".into()))
    );
    let mut loose = oracle(spec(16), "o-region-b");
    assert_eq!(test(&mut loose, &moved, &[0]), Verdict::Fails);
    assert_eq!(
        test(&mut exact, &scene(), &[]),
        Verdict::Fails,
        "a region needs a frame"
    );
}

#[cfg(unix)]
#[test]
fn builds_differ_by_their_output_or_exit() {
    let spec = |old: &str, new: &str| Spec::Builds {
        old: old.into(),
        new: new.into(),
        compare: Compare::Digests,
    };
    let mut same = oracle(spec("/bin/echo", "/bin/echo"), "o-builds-a");
    assert_eq!(test(&mut same, &scene(), &[0, 2]), Verdict::Fails);
    let mut differ = oracle(spec("/bin/echo", "/usr/bin/true"), "o-builds-b");
    assert_eq!(
        test(&mut differ, &scene(), &[0]),
        Verdict::Holds(Signature("builds digests differ".into()))
    );
    let mut exits = oracle(spec("/usr/bin/true", "/usr/bin/false"), "o-builds-c");
    assert_eq!(
        test(&mut exits, &scene(), &[0]),
        Verdict::Holds(Signature("builds digests exit Some(0)/Some(1)".into()))
    );
    assert_eq!(
        test(&mut same, &scene(), &[]),
        Verdict::Fails,
        "digests need a frame"
    );
    let mut checks = oracle(
        Spec::Builds {
            old: "/bin/echo".into(),
            new: "/usr/bin/true".into(),
            compare: Compare::Check,
        },
        "o-builds-d",
    );
    let Verdict::Holds(Signature(seen)) = test(&mut checks, &scene(), &[]) else {
        panic!("echo and true print differently")
    };
    assert!(seen.starts_with("builds check -check "), "{seen}");
}

#[test]
fn a_finding_must_hold_over_a_frame_of_the_case() {
    let mut on_title = oracle(
        Spec::Finding {
            rule: "offscreen".into(),
            layer: Some("title".into()),
            witness: None,
        },
        "o-frames",
    );
    assert_eq!(test(&mut on_title, &scene(), &[]), Verdict::Fails);
    assert_eq!(
        test(&mut on_title, &scene(), &[9]),
        Verdict::Fails,
        "past the scene's 3 frames"
    );
    assert!(matches!(
        test(&mut on_title, &scene(), &[9, 1]),
        Verdict::Holds(_)
    ));
}

#[test]
fn a_witness_holds_against_the_finding() {
    let witness = |w| Spec::Finding {
        rule: "offscreen".into(),
        layer: Some("title".into()),
        witness: Some(w),
    };
    // The title is past the edge: it shows nowhere.
    let mut unseen = oracle(witness(Witness::Unseen), "o-unseen");
    assert_eq!(
        test(&mut unseen, &scene(), &[0]),
        Verdict::Holds(Signature("finding offscreen title unseen".into()))
    );
    let mut seen = scene();
    seen["layers"][1]["position"] = json!([50, 10]);
    seen["dur"] = json!("3f");
    // On the canvas it shows, and no longer leaves it either way.
    assert_eq!(test(&mut unseen, &seen, &[0]), Verdict::Fails);
    // Apart from the square: one of the two shows nothing, so not apart.
    let mut apart = oracle(witness(Witness::Apart { other: "sq".into() }), "o-apart");
    assert_eq!(test(&mut apart, &scene(), &[0]), Verdict::Fails);
}

#[cfg(unix)]
#[test]
fn a_crash_of_a_child_holds_by_how_it_ended() {
    // `false` exits 1 without an answer: a crash, by its code.
    let mut crash = Oracle {
        runner: Runner::Child(Child::of("/usr/bin/false")),
        ..oracle(Spec::Crash, "o-crash")
    };
    assert_eq!(
        test(&mut crash, &scene(), &[0]),
        Verdict::Holds(Signature("exit 1".into()))
    );
}

#[test]
fn a_scene_that_draws_does_not_crash() {
    let mut crash = oracle(Spec::Crash, "o-no-crash");
    assert_eq!(test(&mut crash, &scene(), &[0]), Verdict::Fails);
}

#[test]
fn the_lines_two_checks_differ_by() {
    let old = b"E offscreen title 0-29f +69px; fix: title at=\"795 center\"\nW text_hold title 0-29f 1s <1.1\nOK 2\n";
    let new = b"E offscreen title 0-29f +69px; fix: title position=[155,600]\nW text_hold title 0-29f 1s <1.1\nOK 2\n";
    assert_eq!(
        super::line_difference(old, new),
        "-E offscreen title #-#f +#px; fix: title at=\"# center\" | +E offscreen title #-#f +#px; fix: title position=[#,#]"
    );
    assert_eq!(
        super::line_difference(b"OK 3\n", b"OK 4\n"),
        "",
        "only numbers differ"
    );
}

#[rstest]
#[case(
    "index out of bounds: the len is 3 but the index is 12",
    "index out of bounds: the len is # but the index is #"
)]
#[case("frame 0042 of 120f", "frame # of #f")]
#[case("no digits", "no digits")]
fn numbers_are_hidden(#[case] text: &str, #[case] expected: &str) {
    assert_eq!(hide_numbers(text), expected);
}

#[test]
fn a_panic_is_signed_by_its_file_and_message_not_its_line() {
    let at = |line| Panic {
        file: "crates/x/src/a.rs".into(),
        line,
        message: "len 3 index 9".into(),
    };
    assert_eq!(panic_signature(&at(10)), panic_signature(&at(99)));
    assert_eq!(
        panic_signature(&at(10)),
        Signature("panic x/src/a.rs: len # index #".into())
    );
}

#[rstest]
#[case::registry(
    "/Users/someone/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/vello_common-0.4.0/src/util.rs",
    "vello_common-0.4.0/src/util.rs"
)]
#[case::workspace(
    "crates/nakkash-raster/src/fill/mod.rs",
    "nakkash-raster/src/fill/mod.rs"
)]
#[case::checkout(
    "/home/ci/work/nakkash/crates/nakkash-raster/src/fill.rs",
    "nakkash-raster/src/fill.rs"
)]
#[case::toolchain("/rustc/0123abcd/library/core/src/option.rs", "core/src/option.rs")]
#[case::windows(
    r"C:\Users\a\.cargo\registry\src\idx\linesweeper-0.5.0\src\curve\mod.rs",
    "linesweeper-0.5.0/src/curve/mod.rs"
)]
#[case::no_src("build.rs", "build.rs")]
#[case::src_first("src/main.rs", "src/main.rs")]
fn a_panic_s_file_is_named_from_its_crate_folder_on(#[case] file: &str, #[case] expected: &str) {
    assert_eq!(crate_file(file), expected);
}

#[test]
fn a_panic_is_signed_alike_on_every_machine() {
    let at = |file: &str| Panic {
        file: file.into(),
        line: 7,
        message: "called `Option::unwrap()` on a `None` value".into(),
    };
    let mac = "/Users/a/.cargo/registry/src/index.crates.io-1/linesweeper-0.5.0/src/curve/mod.rs";
    let linux = "/home/b/.cargo/registry/src/index.crates.io-2/linesweeper-0.5.0/src/curve/mod.rs";
    assert_eq!(panic_signature(&at(mac)), panic_signature(&at(linux)));
}

#[rstest]
#[case::its_limit(Run::Stopped(Limit::Memory), Limit::Memory, Verdict::Holds(Signature("stopped by its memory limit".into())))]
#[case::the_other_limit(Run::Stopped(Limit::Time), Limit::Memory, Verdict::Unresolved("stopped by its time limit".into()))]
#[case::an_answer(Run::Observed(Observed { schema: ObservedSchema::V1, answers: vec![], panic: None }), Limit::Time, Verdict::Fails)]
#[case::a_crash(Run::Crashed { code: Some(101), signal: None, stderr: String::new() }, Limit::Time, Verdict::Fails)]
#[case::no_probe(Run::Failed("no binary".into()), Limit::Time, Verdict::Unresolved("no binary".into()))]
fn a_limit_holds_only_when_it_stopped_the_probe(
    #[case] run: Run,
    #[case] limit: Limit,
    #[case] expected: Verdict,
) {
    assert_eq!(stopped(&run, limit), expected);
}

#[cfg(unix)]
#[test]
fn a_child_past_its_wall_time_holds_a_time_limit() {
    // A stand-in that sleeps past its wall time once it is started as the
    // limit predicate starts a binary, its budget then `probe`, and exits
    // otherwise: a system tool stood in before, and GNU `yes` refuses
    // `--mem-mib` where BSD `yes` prints it, so the test failed on Linux
    // alone.
    let bin = script(
        &scratch("o-limit-bin"),
        "nakkash",
        r#"[ "$*" = "--mem-mib 512 probe" ] || exit 3
exec sleep 30"#,
    );
    let child = Child {
        limits: Limits {
            wall_ms: 200,
            resident_mib: 4096,
        },
        ..Child::of(bin)
    };
    let spec = |limit| Spec::Limit {
        limit,
        budget_mib: Some(512),
    };
    let mut time = Oracle {
        runner: Runner::Child(child.clone()),
        ..oracle(spec(Limit::Time), "o-limit-time")
    };
    assert_eq!(
        test(&mut time, &scene(), &[0]),
        Verdict::Holds(Signature("stopped by its time limit".into()))
    );
    let mut memory = Oracle {
        runner: Runner::Child(child),
        ..oracle(spec(Limit::Memory), "o-limit-memory")
    };
    assert_eq!(
        test(&mut memory, &scene(), &[0]),
        Verdict::Unresolved("stopped by its time limit".into())
    );
}

#[test]
fn a_limit_needs_a_probe_in_a_child() {
    let spec = Spec::Limit {
        limit: Limit::Memory,
        budget_mib: None,
    };
    let mut in_process = oracle(spec, "o-limit-in-process");
    assert!(matches!(
        test(&mut in_process, &scene(), &[0]),
        Verdict::Unresolved(_)
    ));
}
