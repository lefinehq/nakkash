# Contributing

Thank you for helping. This project aims to be a codebase people enjoy reading, so small, clear changes with tests are the best kind.

## Who can help

nakkash needs more than Rust code, and you are welcome whichever of these you are:

- **Rust developers:** the renderer, the import, the encoders and the checks. Start with [Architecture](ARCHITECTURE.md) and the rules below.
- **Motion designers:** tell us where a render looks wrong, which presets and easings you reach for, and what a professional result needs. Taste is judged by people, never by a model ([D20](docs/design/decisions/D020-quality-is-measured-in-five-layers.md), [D22](docs/design/decisions/D022-no-ai-judge.md)).
- **People who work in desktop compositing and editing tools:** import your own `.aep` projects and `.mogrt` templates, and open an issue when a frame does not match. A project that renders wrong is the most useful bug report we can get.

## Before you commit

All three must pass:

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

CI runs these commands on Linux on every pull request and again in the merge queue, and on Linux and macOS on each push to `development` and `main`. Pull requests also run the quick jobs (formatting, cargo-deny and the hygiene checks) and the examples' check: `cargo nextest run -p nakkash-cli --test examples`, which runs `nakkash check`, pixel gates included, on every scene in `examples/` and fails on anything it finds ([D107](docs/design/decisions/D107-every-shipped-example-passes-the-whole-check-on-every-pull.md)). Run it before you open a pull request that changes what a scene draws or what the check reports, or that edits an example: it takes about 4 minutes on four threads.

## Disk use and `target/`

A clean `cargo test --workspace` uses about **9 GB** in `target/` on macOS with incremental compilation enabled (and about **12 GB** after adding `cargo clippy --workspace --all-targets`). Dependencies are built without debug info while workspace crates keep line tables ([D305](docs/design/decisions/D305-dependencies-drop-debug-info-and-xtask-prunes-target.md)).

Over days of work on one checkout, `target/` keeps growing because Cargo never removes obsolete hashes from different command or feature combinations, and on macOS unpacked split debug info leaves superseded `.rcgu.o` codegen-unit files behind after every incremental edit.

- **One-shot full runs and gates:** pass `CARGO_INCREMENTAL=0` (for example `CARGO_INCREMENTAL=0 cargo test --workspace`). A clean workspace test build drops to about **4.5 GB** with `0 B` in `incremental/`, at roughly the same clean compile time. CI sets `CARGO_INCREMENTAL=0` for the same reason.
- **Inspect and prune safely without wiping active caches:**

  ```
  cargo xtask target status
  cargo xtask target prune          # dry run by default: prints what would be freed
  cargo xtask target prune --apply  # removes stale copies and superseded .rcgu.o files
  ```

  `prune` removes superseded `.rcgu.o` generations inside kept hashes, stale duplicate `incremental/` folders (and dead crashed sessions), and obsolete `.fingerprint/`, `deps/`, `build/` and `examples/` hashes while keeping the newest `--keep N` copies per unit and per `(package, target, profile, version)` slot (default `2`; pass `--keep 1` for maximum reclamation).
- **Full reset:** run `cargo clean` when switching away from an older checkout or when you want a blank `target/`.

## Branches

- Open pull requests against `development`. They land through the merge queue: `gh pr merge --squash --auto` queues the pull request once its checks pass, and the queue runs CI again on it combined with the newest `development` before it lands. A pull request the queue sends back needs a rebase and a fix; nothing lands on `development` any other way.
- No two pull requests edit a common file to record what they did: a decision is a file of its own and a changelog entry is a fragment (see [Decisions and the changelog](#decisions-and-the-changelog)), so pull requests written side by side land in any order without a rebase.
- `main` only moves forward to a `development` commit whose CI run passed, so `main` is always a commit CI has passed.

## Decisions and the changelog

Both are written one file per change, so two pull requests never edit the same line.

**A decision record** is `docs/design/decisions/D<number>-<slug>.md`, for example `D142-a-layer-may-cast-a-shadow.md`:

- The number is the next free one on `development`, which `cargo xtask decisions next` prints: one past the highest. A lower number that is free belongs to an open pull request; never fill it.
- The slug is the title in lowercase words joined by `-`, at most 60 characters.
- The file starts with the record's heading, `### D142. Title`, and holds that one record. Write it as the records beside it are written.
- Link to it by its file: `[D142](docs/design/decisions/D142-<slug>.md)` from the root, `decisions/D142-….md` from `docs/design/`, `D142-….md` from another record. `docs/design/decisions.md` keeps the introduction and the open questions; nobody lists the records by hand: the folder and the site list them.
- `cargo xtask decisions check` runs in CI. It fails when two records share a number: two pull requests that took the same one each pass alone, and the merge queue sends the later one back to take the next number. It also fails on a record whose name and heading disagree, on a record written into `decisions.md`, and on a link to a decision that is not its file. `cargo xtask decisions fix` rewrites such links, including the old form `decisions.md#d<number>-…`, and `cargo xtask decisions split` moves records written into `decisions.md` into files of their own.

**A changelog entry** is a fragment, `changelog.d/<branch>.<kind>.md`, never an edit to `CHANGELOG.md`:

- `<branch>` is your branch's name with `/` as `-` (`feat-glow-alpha.added.md`); `<kind>` is `added`, `changed`, `deprecated`, `removed`, `fixed` or `security`, Keep a Changelog's sections. A change with entries of two kinds adds two fragments.
- The fragment holds the entries as they will read in `CHANGELOG.md`: list items, links relative to the repository's root. See [changelog.d/README.md](changelog.d/README.md).
- A pull request that touches `crates/` must add one. When it changes nothing a user sees (a refactor, tests, CI), put the trailer `Changelog: none` on its own line in a commit message, or the label `no-changelog` on the pull request (then re-run the hygiene job). `cargo xtask changelog check --base origin/development` runs the check CI runs.

**At a release** a maintainer runs `cargo xtask changelog assemble --release <version> --date <YYYY-MM-DD>`: it moves every fragment into `[Unreleased]`, at the top of its section and newest first, turns that section into the release, opens a new `[Unreleased]` and deletes the fragments. Without `--release` it moves the fragments only. Review the diff, bump `[workspace.package].version` in `Cargo.toml` (refresh `Cargo.lock`), and commit as `chore(release): <version>`. Tagging `v<version>` runs `.github/workflows/release.yml`, which builds, smoke-tests, packages and checksums release archives with `cargo xtask release package`, `checksums` and `verify`, and publishes them to GitHub Releases. To publish `@nakkash/sdk` alongside a release, bump `packages/sdk/package.json` and run `bun install --no-save && bun run build && npm publish --access public` inside `packages/sdk/`.

## Where tests live

There is no test code in `src/`. Unit tests for `crates/<c>/src/<path>.rs` live in `crates/<c>/tests/unit/<path>.rs`. The source file ends with a child module that points at them, so the tests can still reach private items:

```rust
#[cfg(test)]
#[path = "../tests/unit/curve.rs"]
mod tests;
```

The path is relative to the source file's directory. There is no `tests/unit/main.rs`, so Cargo does not build the folder as a test target. Tests that use only the public API (such as the CLI tests) stay directly in `tests/`. `include_str!` paths are relative to the test file.

Tests check an error's `kind`, `path` and `expected`, not its wording. Each crate pins the wording of its errors once, in an `insta` snapshot that lists one input per error with its full text, so rewording a message changes one snapshot, not many tests.

## Tools

- **Coverage:** `cargo install cargo-llvm-cov`, then `cargo llvm-cov --workspace --fail-under-lines 85`. CI fails below 85% line coverage.
- **Licences and advisories:** `cargo install cargo-deny --locked`, then `cargo deny check`. The policy is in `deny.toml`: permissive licences only.
- **Property tests:** `proptest` checks that every parser of user text never panics on arbitrary strings, and that printing then parsing gives back the same value.
- **Snapshot tests:** `insta` is for tests of text output. Run `cargo insta review` (from `cargo install cargo-insta`) to accept or reject changed snapshots, and commit the `.snap` files.
- **Tests:** CI runs `cargo nextest run --workspace` (from `cargo install cargo-nextest`), then `cargo test --workspace --doc` for the doctests. A test that runs one check over several inputs is one `#[rstest]` with a `#[case]` per input. Test files that compare large values use `pretty_assertions::assert_eq`.
- **Hygiene:** `typos` checks spelling (chunk tags and codes are allowed in `_typos.toml`), `taplo fmt --check` checks TOML formatting, and `cargo machete` finds unused dependencies. `cargo xtask decisions check` and `cargo xtask changelog check` check the decision records and the changelog fragments (see [Decisions and the changelog](#decisions-and-the-changelog)).

## Standard crates

Reach for these before writing an impl by hand:

- **`strum`:** enum names: `Display`, `FromStr`, a list of every variant.
- **`derive_more`:** boilerplate `Display`, `From`, `Deref` and constructors.
- **`kurbo`:** geometry: `Rect`, `Point`, `Vec2`, `Affine`. It is also the geometry Vello draws with.

A hand-written impl is for real logic only.

## How errors work

Every failure in every crate is one type, `nakkash_format::Diagnostic`. It prints as `path: message; expected form`, where the path and the expected form are each optional:

```
card.rect: `300xx` is not a valid rectangle; expected `<width>x<height> [r<radius>]`, e.g. `300x400 r24`
```

Build one with the builder, never with `format!` or a helper of your own:

```rust
use nakkash_format::{Diagnostic, Kind};

Diagnostic::syntax("`300xx` is not a valid rectangle").expected("`<width>x<height>`, e.g. `300x400`");
Diagnostic::unknown("curve", "fast", ["linear", "ease-out"]); // lists the allowed names
Diagnostic::new(Kind::Conflict, "`font` only applies to text layers").at("font");
```

- **`syntax`, `unknown`, `new(kind, …)`, `io`** start a diagnostic. `unknown` writes the list of allowed names itself, so pass the names from their table (names are data, [D27](docs/design/decisions/D027-one-generic-property-model.md)).
- **`expected`** sets the accepted form, with an example. `or_expected` adds another form to it.
- **`at`** sets the place where the error happened: an `Address` for anything inside the scene (`Place::of_layer(id)` for a layer), or text for a place outside it, such as a key in an imported file. **`under`** puts an outer path in front of it, so a nested parser reports its own place and the caller adds the key: `parse().map_err(|e| e.under("rect"))`.
- **Every `Syntax` and `UnknownName` error has an expected form.** A test for a new error should check it.
- **`Kind`** says what went wrong: `Syntax`, `UnknownName`, `OutOfRange`, `Missing`, `Conflict`, `WrongType`, `Invalid` or `Io`. `Kind::exit_code()` is the one place that maps it to the command's exit code, which is 2 for every kind today. (`check` exits 1 when it finds violations, which are results, not errors.)

## Adding a shorthand

A shorthand is a short string such as `"300x400 r24"`. Write it as a small `winnow` grammar, a `FromStr` impl that runs it, and a `Form` impl. Never read it character by character.

```rust
impl FromStr for RectShape {
    type Err = Diagnostic;
    fn from_str(text: &str) -> Result<RectShape> {
        parse_whole(text, rect, "rectangle", EXPECTED)
    }
}
impl Form for RectShape {
    const FORM: &str = EXPECTED; // shown when the value is not a string
}
```

- Build the grammar from the pieces in `nakkash_format::grammar` (`number`, `word`, `blank0`, `blank1`, `ends_with`). They read numbers and spaces the same way everywhere.
- `parse_whole` fits a grammar with one kind of failure. When failures differ, give the grammar one private reason enum, raise a reason where it fails, and turn it into a `Diagnostic` once with `parse_all` (see `shorthand/font.rs`).
- Use the type as `Shorthand<T>` in `doc.rs`. serde reads it from the document for free, and a value that is not a string is told `T::FORM`.
- Add unit tests that check each error's `kind`, `path` and `expected`, a line for it in the crate's error-message snapshot, and a never-panic `proptest`.

## Adding a field

1. **Document:** add the field to `SceneDoc` or `LayerDoc` in `crates/nakkash-format/src/doc.rs`, as `Option<Shorthand<T>>` (or a plain type), with a `///` doc. It stays `Option` so that `validate` can report a missing key, with an example.
2. **Key:** add the key's spelling to `parse::key` and to `SCENE_KEYS` or `LAYER_KEYS`, in the same order as the fields. A unit test keeps them in step.
3. **Rule:** read it in `crates/nakkash-format/src/validate.rs`, the one place that checks values and rules that span several keys. Parse a shorthand with `parse_at(key)`, which puts the key in the error path, and return a `Diagnostic` for any rule that fails:

   ```rust
   fn font_only_on_text(doc: &LayerDoc) -> Result<()> {
       match doc.font {
           None => Ok(()),
           Some(_) => Err(Diagnostic::new(Kind::Conflict, "`font` only applies to text layers")
               .at(FONT)
               .expected("`font` only next to `text`")),
       }
   }
   ```

4. **Test:** add a test in `crates/nakkash-format/tests/unit/validate.rs` for the good value and for each error (its `kind`, `path` and `expected`), and add the error to the error-message snapshot.

Edits already reach the new key: `card fill=#FF0000` and nested keys such as `card anim.opacity="0 -> 1 @0-12f"` write into the document, and `validate` checks the result.

## Logs and timings

Logs go to stderr, never stdout, so command output stays clean for agents. They are off by default.

- **Enable them** with `--log <level>` (default `off`, so a plain failing run prints only its `error:` line), or with `NAKKASH_LOG`, which takes `EnvFilter` directives such as `NAKKASH_LOG=warn,nakkash_query=debug` and wins over `--log`. An invalid `NAKKASH_LOG` is ignored with one `WARN` log line. Add `--log-format json` for one JSON object per line.
- **Time the steps** with `--timings`, which prints a line such as `timings read=0.05ms parse=0.40ms compile=0.02ms check=0.45ms` to stderr at the end. With `--log-format json` the timings are one `info` event instead (target `nakkash::timings`, a field per step in milliseconds).
- **Emit them** with the `tracing` macros only. Library crates never print and never install a subscriber; `nakkash_engine::telemetry` does that for binaries and tests. Every engine step runs through the engine's private `stage` wrapper (`crates/nakkash-engine/src/stage.rs`), which opens the step's span and logs its failure, so a step never logs its own errors. The timings recognise a step by its span's target and name, not by a field.
- **Name fields** in `snake_case`, with counts as plain names (`layers`, `violations`) and a layer id as `id`.
- **Pick the level** by who needs it:
  - `error`: failures shown to the user
  - `warn`: suspicious input
  - `info`: one line per command
  - `debug`: per step
  - `trace`: per frame

## Rules

- **Every change comes with tests.** New behaviour gets a test that fails without it; a bug fix gets a test that reproduces the bug. Tests ship in the same commit as the code.
- **Document the code.** Every crate and module starts with a `//!` doc saying what it is for and where it sits in the pipeline. Every public item has a `///` doc. Non-obvious logic gets a short comment saying why.
- **Use our own vocabulary.** We do not use other products' names or trademarks in code, identifiers, docs or examples. Other tools may be named only in factual, reproducible benchmark comparisons. See [D18](docs/design/decisions/D018-naming-rule.md).
- **Write docs the way we write docs.** See [How we write docs](docs/README.md#how-we-write-docs).
- **Print numbers with `nakkash_format::fmt_num`** so output is stable.

## Commits

- Use [Conventional Commits](https://www.conventionalcommits.org/) in English, for example `feat: add colour parsing` or `fix: reject negative times`.
- Sign your commits (`git commit -S`).
- Keep each commit to one task, with its tests.

## Licensing of contributions

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall
be dual licensed as above (`MIT OR Apache-2.0`), without any additional terms
or conditions.
