### D305. Dependencies drop debug info and xtask prunes target

**Status:** proposed, 2026-12-23.

**Context.** Long-lived checkouts grew `target/` to 31–130 GiB on macOS even after `[profile.dev]` switched to `debug = "line-tables-only"`. Profiling two real checkouts showed three separate causes:

1. **Superseded `.rcgu.o` files under macOS unpacked split debug info:** on every incremental edit, `rustc` writes new `<unit>-<hash>.<cgu>.<content_hash>.rcgu.o` files in `target/debug/deps/` without deleting previous generations. Six small edits to `nakkash-raster` leaked `1,280` files (`419.6 MiB`, about `70 MiB` per edit). On one active checkout (`129.88 GiB`), `422,954` `.rcgu.o` files accounted for `77.21 GiB`, of which `369,655` files (`67.7 GiB`) were superseded generations of the exact same `(unit-hash, cgu)` slot. Changing `split-debuginfo` globally was rejected after measuring `nakkash-raster` unit-test builds: `packed` ran 30% slower (`57.4 s` vs `44.2 s`) at the same disk size (`1.0 GiB`), and `off` ran 2.2× slower (`99 s` vs `44.2 s`) for only 5% less disk.
2. **Third-party crates inherited line-table debug info:** `[profile.dev] debug = "line-tables-only"` still emitted line tables and loose `.rcgu.o` files for every external dependency (`vello_cpu`, `read-fonts`, `skrifa`, `boa_engine`, `rav1e`, etc.), even though backtraces only need file and line inside our own workspace crates.
3. **Unbounded old-hash accumulation across commands and feature sets:** switching between `cargo test --workspace`, targeted `cargo test -p <crate>` runs (which unify different feature subsets of `syn`, `proc-macro2`, `serde`, and `vello_cpu`), and `cargo clippy --workspace --all-targets` creates distinct metadata hashes in `.fingerprint/`, `deps/`, `build/`, and `incremental/` that Cargo never garbage-collects. One active checkout held `575` incremental folders across `69` distinct units (`36.30 GiB`, `8.3×` copies per unit).

**Decision.**

- Set `[profile.dev.package."*"] debug = false` in root `Cargo.toml` so external dependencies emit no debug info or split-debuginfo object files, while workspace crates keep `[profile.dev] debug = "line-tables-only"` (preserving exact file and line numbers in panics and backtraces).
- Add `cargo xtask target status` and `cargo xtask target prune [--apply] [--keep N] [--dir DIR]` to `crates/xtask` (standard library only, dry-run by default). `prune` removes:
  1. superseded incremental `.rcgu.o` generations inside kept metadata hashes (keeping only the newest file per `(unit-hash, cgu)` slot),
  2. older duplicate `incremental/<unit>-<hash>/` folders beyond `keep` per unit (default `2`) and dead older `s-*` session folders inside kept incremental directories, and
  3. obsolete metadata-hash entries in `.fingerprint/`, `deps/`, `build/`, and `examples/` beyond `keep` per `(package, target_json, profile, path, target, compile_kind)` slot (keeping distinct versions of multi-version dependencies and distinct profiles intact).
- Set `CARGO_INCREMENTAL: "0"` in `.github/workflows/ci.yml` and `.github/workflows/references.yml`, and document expected disk use, `CARGO_INCREMENTAL=0` for one-shot local gates, and `cargo xtask target` in `CONTRIBUTING.md`.

**Why.** Dropping debug info only on external dependencies cuts clean `target/` size and `.rcgu.o` count without trading away workspace backtraces or `nakkash-raster` incremental rebuild speed. Grouping `.fingerprint/` entries by the full `(package, target_json, profile, path, target, compile_kind)` tuple guarantees that pruning never deletes a live version of a multi-version dependency or breaks a warm `cargo test` / `cargo clippy` cache, while reclaiming the bulk of disk growth (measured `115.19 GiB` of `129.88 GiB` / `88.7%` on an active checkout with `--keep 2`, and `121.27 GiB` / `93.4%` with `--keep 1`).

**Measured (macOS Apple Silicon, Rust 1.92):**

| Metric | Before | After | Delta |
| --- | --- | --- | --- |
| Clean `cargo test --workspace --no-run` (`target/`) | `9.74 GB` (`39,649` files) | `9.01 GB` (`38,303` files) | `-724 MB` (`-7.4%`; `.rcgu.o` `-27.8%`) |
| Clean `cargo test --workspace --no-run` (wall time) | `104.4 s` | `103.3 s` | `-1.1 s` |
| Clean `CARGO_INCREMENTAL=0 cargo test --workspace --no-run` | — | `4.5 GB` (`0 B` incremental, `104.7 s`) | `-54%` vs default baseline |
| `nakkash-raster` edit rebuild (`--lib`, median of 3 code edits) | `1.49 s` | `1.56 s` | `+0.07 s` (within noise) |
| After `cargo clippy --workspace --all-targets` + `test` | `13.28 GB` (`clippy` `32.5 s`) | `12.22 GB` (`clippy` `25.4 s`) | `-1.07 GB` (`-8.0%`), `clippy` `-22%` |
| Re-running `test` + `clippy` right after `xtask target prune --apply` | — | `0.16 s` + `0.13 s` (`0` crates recompiled) | Warm cache intact |

**Consequences.** Workspace panics and backtraces keep file and line numbers; stepping into third-party crate internals with a debugger requires overriding `CARGO_PROFILE_DEV_PACKAGE_<CRATE>_DEBUG=true` locally. Contributors and automated loops have a single dry-run-by-default command (`cargo xtask target prune`) to keep `target/` bounded without throwing away active incremental caches.
