//! Every scene shipped in `examples/` and in the skills (the cuts of
//! `nakkash-film`, the shots of `nakkash-shots`, the charts of
//! `nakkash-data`) passes `nakkash check` with nothing broken: the whole command, its rules over every frame and its pixel
//! gates (`contrast`, `flash`), held to no `E` or `W` line and exit code 0.
//! What it measured may be past a reference (D493).
//! Every batch shipped there checks each of its variants the same way.
//!
//! The cases are the files themselves (`#[files]`), so a new example is
//! checked without being listed. Three kinds of file are left out of the
//! scene cases: a batch (`batch.json`), which has its own case; the
//! compositions of a split scene (`split/comps/`), which are checked as
//! part of the scene that includes them; and the flagship showcases under
//! `showcase/`, whose external media plates are fetched from the release
//! asset pack via `examples/showcase/fetch-assets.sh` rather than checked
//! into git.
//!
//! The check is the same in every build profile: no profile runs less of
//! it. Its gates draw every frame of a film, which in a plain debug build,
//! where our crates are not optimised, took 50 to 110 times a release
//! build's time (`screen-pin.json`: 299 s against 5.9 s; the three films
//! from 16 minutes to over an hour each). So the crates that draw a frame,
//! and the path operations under `merge`, are optimised in debug builds too
//! (`Cargo.toml`), keeping their overflow checks and debug assertions: a
//! debug check of `screen-pin.json` then takes 14 s, and this whole file
//! about 4 minutes on four test threads, the product launch film being the
//! longest at under 4 minutes. A release build was the other way to make
//! it affordable, but it would have been a second build in CI and a test
//! that differs between profiles; an optimised crate costs about a second
//! more to rebuild after an edit.
//!
//! CI runs this file in a job of its own on every pull request and push,
//! as well as in the workspace run on push, so a change that breaks an
//! example fails before it merges ([D107]).
//!
//! [D107]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D107-every-shipped-example-passes-the-whole-check-on-every-pull.md

mod support;

use std::fs;
use std::path::{Path, PathBuf};

use rstest::rstest;
use support::{arg, nakkash, stdout};

/// `nakkash check` on `scene` prints nothing broken and exits 0.
fn passes_check(scene: &Path) {
    let out = nakkash(&["check", arg(scene)]);
    let text = stdout(&out);
    assert!(
        text.lines()
            .all(|line| line.starts_with("OK ") || line.starts_with("MEASURED ")),
        "{}:\n{text}",
        scene.display()
    );
    assert_eq!(out.status.code(), Some(0), "{}", scene.display());
}

/// `nakkash batch --check` on `batch` applies and checks each of its
/// `variants`, rendering nothing, and every one passes.
fn every_variant_passes_check(batch: &Path, variants: usize) {
    let out = nakkash(&["batch", arg(batch), "--check"]);
    let text = stdout(&out);
    assert!(
        text.ends_with(&format!(
            "{variants} checked, 0 refused, 0 failed their check\n"
        )),
        "{}:\n{text}",
        batch.display()
    );
    assert_eq!(out.status.code(), Some(0), "{}:\n{text}", batch.display());
}

#[rstest]
fn a_shipped_example_passes_check(
    #[files("../../examples/**/*.json")]
    #[exclude("/batch\\.json$")]
    #[exclude("/split/comps/")]
    #[exclude("/showcase/")]
    scene: PathBuf,
) {
    passes_check(&scene);
}

/// The scenes an agent copies its cuts from, in the `nakkash-film` skill.
#[rstest]
fn a_cut_of_the_film_skill_passes_check(
    #[files("../../skills/nakkash-film/cuts/*.json")] scene: PathBuf,
) {
    passes_check(&scene);
}

/// The scenes the `nakkash-shots` skill places in a film.
#[rstest]
fn a_shot_of_the_shots_skill_passes_check(
    #[files("../../skills/nakkash-shots/shots/*.json")] scene: PathBuf,
) {
    passes_check(&scene);
}

/// The charts the `nakkash-data` skill made from its samples.
#[rstest]
fn a_chart_of_the_data_skill_passes_check(
    #[files("../../skills/nakkash-data/charts/*.json")] scene: PathBuf,
) {
    passes_check(&scene);
}

#[rstest]
fn a_shipped_batch_checks_every_variant(#[files("../../examples/**/batch.json")] batch: PathBuf) {
    let text = fs::read_to_string(&batch).expect("read the batch");
    let manifest: serde_json::Value = serde_json::from_str(&text).expect("a JSON batch");
    let variants = manifest["variants"].as_array().expect("variants").len();
    assert!(variants > 0, "{}: no variants", batch.display());
    every_variant_passes_check(&batch, variants);
}
