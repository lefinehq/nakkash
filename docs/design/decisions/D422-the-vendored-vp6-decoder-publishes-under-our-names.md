### D422. The vendored VP6 decoder publishes under our names

**Status:** proposed, 2026-12-25.

**Context.** `nakkash-video` reads VP6 footage with three crates vendored under `vendor/nihav-vp6` ([D313](D313-vp6-footage-in-flv-files-decodes-through-nihav.md)). They were path dependencies without a version and marked `publish = false`, and they are not on crates.io, so `nakkash-video`, and every crate that depends on it, could not be published. The rasteriser fork changed too since `nakkash-vello-cpu 0.4.0` was published: blends of 8-bit pixels are rounded once ([D310](D310-fast-quality-lays-a-blend-in-floats-and-rounds-it-once.md)). Published without a new version, `cargo install` would have drawn with the old one.

**Decision.** As for the rasteriser ([D304](D304-the-crates-publish-with-a-temporary-vello-cpu-fork.md)):

- The three crates are named `nakkash-nihav-core`, `nakkash-nihav-codec-support` and `nakkash-nihav-duck`, version `0.1.0`, and keep their library names, so no Rust source changes. Each carries the MIT notice, its author and where it came from.
- `nakkash-vello-cpu` is `0.4.1`, and what draws asks for at least that.
- A change to a crate under `vendor/` raises its version in the same release.

**Why.** Leaving VP6 out of the published crates would make the installed command read less than the released binary. Copying the decoder into `nakkash-video` would mix its licence and author into our crate.

**Consequences.** A release publishes four crates from `vendor/` before the workspace's own. The names on crates.io are permanent; a version can be yanked, not deleted.
