### D304. The crates publish with a temporary vello_cpu fork

**Status:** proposed, 2026-12-23.

**Context.** Publishing the workspace crates to `crates.io` so users can run `cargo install --locked nakkash` was blocked by three packaging constraints:
1. The root `Cargo.toml` patched upstream `vello_cpu 0.4.0` through `[patch.crates-io]` to the vendored copy in `vendor/vello_cpu` carrying our SIMD `highp` pack ([D90](D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md)) and 8-bit nearest-level rounding ([D301](D301-fast-quality-rounds-each-8-bit-product-to-the-nearest-level.md)). `crates.io` refuses crates that rely on local `[patch.crates-io]` path overrides.
2. `nakkash-cli` embedded `../../skills/...` directly from the repository root, which lies outside the crate directory when unpacked from a `.crate` archive, and its binary package was named `nakkash-cli` rather than `nakkash`.
3. Integration and unit tests in several crates include fixtures outside their crate folder (`docs/`, `examples/`, or sibling crates' `tests/fixtures/`).

**Decision.**
- Publish `vendor/vello_cpu` temporarily as `nakkash-vello-cpu 0.4.0` under its original `Apache-2.0 OR MIT` license, keeping its `[lib]` name as `vello_cpu` and depending on it via Cargo package renaming (`vello_cpu = { package = "nakkash-vello-cpu", version = "0.4.0", path = "vendor/vello_cpu" }`) so `[patch.crates-io]` is removed with zero Rust source changes. Once upstream merges equivalent SIMD pack and rounding changes, switch back to upstream `vello_cpu` and retire `nakkash-vello-cpu`.
- Add a thin `crates/nakkash` binary crate (`[[bin]] name = "nakkash"`) delegating to `nakkash_cli::run()` so `cargo install --locked nakkash` installs only the `nakkash` binary while `nakkash-cli` continues to work unchanged for workspace scripts and tests.
- Symlink `crates/nakkash-cli/skills -> ../../skills` and resolve `NAKKASH_SKILLS_DIR` in `crates/nakkash-cli/build.rs` so `cargo package` bundles the embedded skills inside the published `nakkash-cli` archive while keeping a single source of truth in `skills/`.
- Set `publish = true` at `[workspace.package]` (overridden to `publish = false` for internal-only `xtask` and `nakkash-eval`), version all non-dev internal path dependencies at `1.0.0`, and set `exclude = ["tests/**"]` on published crates whose tests reach outside their crate directory.

**Why.** Waiting for an upstream `vello_cpu` release would block `crates.io` distribution indefinitely while early users are already asking for `cargo install nakkash`. A clearly labelled temporary fork crate preserves exact `D90` performance and `D301` pixel fidelity under the upstream license, keeps `vendor/vello_cpu` in place for existing hygiene rules, and requires only a two-line manifest revert once upstream ships. Keeping `[dev-dependencies]` path-only and excluding `tests/**` from `.crate` archives avoids publishing multi-megabyte test fixtures and cyclic dev-dependencies while leaving local workspace `cargo test` completely untouched.

**Consequences.** All 29 workspace crates plus `nakkash-vello-cpu 0.4.0` publish cleanly via `cargo publish --workspace`, and `cargo install --locked nakkash` builds from `crates.io` with embedded skills intact. Future workspace version bumps update the internal `version = "..."` specifiers alongside `[workspace.package].version`, and upstreaming `D90`/`D301` remains tracked so `nakkash-vello-cpu` can be retired.
