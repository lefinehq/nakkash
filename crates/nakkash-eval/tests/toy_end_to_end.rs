//! The toy end-to-end test (Plan B Task 15): a tiny crate (`tests/toy/`,
//! a workspace of its own) is built plainly and with coverage counters,
//! each of its frames drawn and covered; then, for every mutation
//! operator, a mutation of it is built, judged and selected, and every
//! frame drawn again. Every frame the selection calls unaffected must print
//! its base hash, and each operator must change at least one frame it calls
//! affected, by what it draws (a frame stopped for running too long does
//! not count).
//!
//! It needs the toolchain's coverage tools (`llvm-tools`) and builds the
//! toy many times, so it is ignored by default and runs in Plan B's
//! verification: `cargo nextest run -p nakkash-eval --run-ignored only
//! toy_end_to_end`. Its trees and builds live under the workspace's
//! `target/nakkash-eval-toy/`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use nakkash_eval::change::{Change, Side};
use nakkash_eval::mutate::{apply, generate};
use nakkash_eval::profile::table::{Executed, FunctionTable, Roots};
use nakkash_eval::profile::{export, text};
use nakkash_eval::rules::{Operator, Rules};
use nakkash_eval::select::Affected;
use nakkash_eval::source::cfg::Known;

/// The toy's frames.
const FRAMES: u64 = 7;

/// The toy's sources.
fn toy() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/toy")
}

/// A folder for `name` under the workspace's `target/nakkash-eval-toy/`,
/// made empty.
fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/nakkash-eval-toy")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// Runs `command`, panicking with its stderr when it fails; returns its
/// stdout.
fn run(command: &mut Command) -> String {
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{command:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// A git checkout `name` holding the toy's sources, with `edit` (a file
/// and its text) made.
fn checkout(name: &str, edit: Option<(&str, &str)>) -> PathBuf {
    let dir = scratch(name);
    for file in [
        "Cargo.toml",
        "Cargo.lock",
        "src/main.rs",
        "src/shapes.rs",
        "src/order.rs",
        "src/blend.rs",
    ] {
        let to = dir.join(file);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::copy(toy().join(file), to).unwrap();
    }
    if let Some((file, text)) = edit {
        fs::write(dir.join(file), text).unwrap();
    }
    run(Command::new("git").arg("-C").arg(&dir).args(["init", "-q"]));
    dir
}

/// Builds the toy at `tree` into `target`, with coverage counters when
/// `counted`; the binary's path, or none when it does not build.
fn build(tree: &Path, target: &Path, counted: bool) -> Option<PathBuf> {
    let mut command = Command::new("cargo");
    command
        .args([
            "build",
            "--release",
            "--locked",
            "--quiet",
            "--manifest-path",
        ])
        .arg(tree.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", target)
        .env_remove("RUSTFLAGS");
    if counted {
        command.env("RUSTFLAGS", "-C instrument-coverage");
    }
    let built = command.status().unwrap().success();
    built.then(|| target.join("release/nakkash"))
}

/// How long one frame may draw: a mutation may make a loop endless (a
/// deleted `+= 1`, a step of 0).
const FRAME_LIMIT: Duration = Duration::from_secs(10);

/// What a frame that ran past [`FRAME_LIMIT`] draws.
const RAN_PAST: &str = "failed: ran past the limit";

/// Each frame's hash line, drawn by `binary`, or how it failed.
fn hashes(binary: &Path) -> Vec<String> {
    (0..FRAMES).map(|frame| drawn(binary, frame)).collect()
}

/// Frame `frame`'s hash line, drawn by `binary`, or how it failed: its
/// exit, or that it ran past [`FRAME_LIMIT`] and was stopped.
fn drawn(binary: &Path, frame: u64) -> String {
    // A binary with counters writes them beside it, never into the folder
    // the test runs in.
    let mut child = Command::new(binary)
        .arg(frame.to_string())
        .env("LLVM_PROFILE_FILE", binary.with_extension("profraw"))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > FRAME_LIMIT {
            child.kill().unwrap();
            child.wait().unwrap();
            return RAN_PAST.to_owned();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let output = child.wait_with_output().unwrap();
    match output.status.success() {
        true => String::from_utf8_lossy(&output.stdout).into_owned(),
        false => format!("failed: {}", output.status),
    }
}

/// The toolchain's tool folder and sysroot.
fn tools() -> (PathBuf, PathBuf) {
    let print = |what: &str| {
        run(Command::new("rustc").args(["--print", what]))
            .trim()
            .to_owned()
    };
    let sysroot = PathBuf::from(print("sysroot"));
    let host = print("host-tuple");
    (sysroot.join("lib/rustlib").join(host).join("bin"), sysroot)
}

/// What `binary` counted in a run drawing `frame`, merged as text.
fn counted(binary: &Path, tools: &Path, work: &Path, frame: u64) -> String {
    let raw = work.join(format!("f{frame}.profraw"));
    let _ = fs::remove_file(&raw);
    run(Command::new(binary)
        .arg(frame.to_string())
        .env("LLVM_PROFILE_FILE", &raw));
    run(Command::new(tools.join("llvm-profdata"))
        .args(["merge", "--text", "-o", "-"])
        .arg(&raw))
}

/// The toy's function table and what each frame ran.
fn coverage(tree: &Path, binary: &Path, work: &Path) -> (FunctionTable, Vec<Executed>) {
    let (tools, sysroot) = tools();
    let exported = run(Command::new(tools.join("llvm-cov"))
        .args(["export", "-format=text", "-empty-profile"])
        .arg(binary));
    let exported = export::read(exported.as_bytes()).unwrap();
    let cargo_home = std::env::var_os("CARGO_HOME").map_or_else(
        || Path::new(&std::env::var_os("HOME").unwrap()).join(".cargo"),
        PathBuf::from,
    );
    let roots = Roots {
        tree: tree.to_path_buf(),
        given: tree.to_path_buf(),
        toolchain: vec![PathBuf::from("/rustc"), sysroot],
        cargo_home,
    };
    let baseline = text::parse(&counted(binary, &tools, work, 0)).unwrap();
    let crates: BTreeSet<String> = (nakkash_eval::source::crates::closure(tree).unwrap())
        .into_iter()
        .map(|root| root.krate)
        .collect();
    let table = FunctionTable::from_export(&exported, &roots, &baseline, &crates).unwrap();
    let ran = (0..FRAMES)
        .map(|frame| {
            let profile = text::parse(&counted(binary, &tools, work, frame)).unwrap();
            table.executed(&profile).unwrap()
        })
        .collect();
    (table, ran)
}

/// Whether a frame that ran `executed` is affected by `affected`.
fn affects(affected: &Affected, executed: &Executed) -> bool {
    match affected {
        Affected::Plain(_) | Affected::Global(_) => true,
        Affected::Functions(functions) => executed.0.iter().any(|(id, _)| functions.contains(id)),
    }
}

#[test]
#[ignore = "needs the toolchain's coverage tools; runs in Plan B's verification"]
fn toy_end_to_end() {
    let base = checkout("base", None);
    let plain = build(&base, &scratch("target-plain"), false).expect("the toy builds");
    let instrumented =
        build(&base, &scratch("target-counted"), true).expect("the toy builds with counters");
    let recorded = hashes(&plain);
    assert!(
        recorded.iter().all(|line| line.starts_with("{\"frame\"")),
        "the base draws every frame: {recorded:?}"
    );
    assert_eq!(hashes(&instrumented), recorded, "counters change no frame");
    let (table, ran) = coverage(&base, &instrumented, &scratch("work"));
    let base_side = Side::of(&base).unwrap();
    let mut rules = Rules::compiled().unwrap();
    rules.mutate.crates = vec!["toy".to_owned()];
    let known = Known::named(&format!(
        "{}-{}",
        std::env::consts::ARCH,
        std::env::consts::OS
    ));
    let mutations = generate(
        &base,
        &base_side.roots,
        &base_side.index,
        &rules,
        1,
        usize::MAX,
    )
    .unwrap();
    let operators: BTreeSet<Operator> = rules.mutate.operators.iter().copied().collect();
    for operator in operators {
        let mut changed_one = false;
        let ours = mutations.iter().filter(|m| m.operator == operator);
        for (at, mutation) in ours.enumerate() {
            let file = mutation.edits[0].file.clone();
            let original = fs::read_to_string(file.under(&base)).unwrap();
            let text = apply(&original, &mutation.edits).unwrap();
            let name = format!("{operator:?}-{at}");
            let candidate = checkout(&name, Some((file.as_str(), text.as_str())));
            let Some(binary) = build(&candidate, &scratch(&format!("target-{name}")), false) else {
                continue;
            };
            let side = Side::of(&candidate).unwrap();
            let change = Change::of(&base_side, &side, &rules, known).unwrap();
            let affected = Affected::of(&change.verdict, &base_side.index, &table);
            let drawn = hashes(&binary);
            for (frame, executed) in ran.iter().enumerate() {
                let same = drawn[frame] == recorded[frame];
                assert!(
                    affects(&affected, executed) || same,
                    "{operator:?} {mutation:?}: frame {frame} was called unaffected but drew {} instead of {}",
                    drawn[frame].trim(),
                    recorded[frame].trim()
                );
                // A frame stopped at the limit shows the mutation reached
                // it, not that the selection told it apart by its output.
                changed_one |= affects(&affected, executed) && !same && drawn[frame] != RAN_PAST;
            }
        }
        assert!(
            changed_one,
            "no mutation of {operator:?} changed a frame it affects"
        );
    }
}
