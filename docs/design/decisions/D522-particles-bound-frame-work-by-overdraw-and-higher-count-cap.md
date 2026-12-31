### D522. Particles bound frame work by overdraw and a higher count cap

**Status:** accepted, 2026-12-31.

**Context.** Both `particles` and `particle-world` in `crates/nakkash-raster/src/particles.rs` previously enforced a flat `MOST_PARTICLES = 20_000` count ceiling regardless of particle size. That failed in both directions:

1. **Dense fine-particle scenes were truncated.** In corpus sample `m827` (a logo reveal emitting 1–3 px `faded` dots at a rate ramping from 7,200 to 36,000 per second over a 3.15 s longevity), live particle counts climb to `113,258`. The flat 20,000 cap dropped up to 82.3 % of live particles (`93,258`), freezing the reveal's mean luminance once the cap filled. Scanning the 198-sample corpus confirmed no other sample approaches 20,000 live particles (the next largest particle layers have ~250 live dots, and all `particle-world` layers stay below 300).
2. **Giant-particle frames remained unbounded.** A scene with 20,000 `500 px` particles passed the flat count cap yet attempted billions of pixel evaluations.

**Decision.**
- Raise `MOST_PARTICLES` from `20_000` to `200_000` to keep per-particle iteration and memory bounded even for tiny or zero-sized particles, using overflow-safe `last.saturating_sub((MOST_PARTICLES - 1) as u64)` indexing and guarding non-finite or negative `births.at(now)`.
- Add `MOST_OVERDRAW = 20.0`, bounding total unclipped grid-space particle bounding-box area per frame as a multiple of `pixels.width() * pixels.height()`. Each visible particle (`opacity > 0`) charges `min((w * h) / grid_area, 1.0)` (or `1.0` if non-finite) via `overdraw_share`, matching the worst-case clipped pixel work of a single particle. Zero-opacity particles charge `0.0`.
- Evaluate the overdraw budget newest to oldest in both `particles` (a zero-allocation Pass 1 selecting `start_i`, followed by oldest-to-newest Pass 2 drawing) and `particle-world` (collecting live particles newest to oldest, stopping when `used_overdraw + cost > MOST_OVERDRAW`, then reversing to restore oldest-to-newest ordering before depth sorting for `over` transfer). On backwards scans, a `None` from `births.passes` skips via `continue` rather than `break`.
- Compute `Line` bounding-box deltas in layer space and map them through the linear part of `space.transform` (translation-free).

**Why.** Dividing each unclipped grid-space bounding box by `grid_area` keeps the overdraw budget scale-invariant under uniform `supersample` (both numerator and denominator scale by `scale²`, cancelling in `f64`). Avoiding grid clipping and translation keeps the surviving particle set invariant under `translate`. Scenes within budget draw bit-for-bit identically to before, while dense fine-particle scenes (`m827` at `113,258` 1–3 px dots, ~1.5× overdraw) draw every live particle and giant-particle frames cap cleanly at 20× grid area.

**Verification.**
- Unit and integration tests: `nakkash-raster` (`1256` lib including `30` in `particles`, plus `4` + `18` in `budget` including `giant_particles_stay_within_time_and_memory_budget` + `11` + `5`, `3` ignored) and `nakkash-fuzz --test cases --release` (`1` passed, including `relation-supersample-102`). `nakkash-engine --test compat` passed `the_corpus_uses_every_name_the_format_knows` and `compat__v1__effects.snap`, stopping only on the pre-existing missing `compat__v1__media-alpha.snap` from D513 (`.snap.new` removed).
- Fuzz calibration (`./target/release/nakkash`): `supersample` (`--seeds 200`): `tested 200 unresolved 188 violated 0 kept: largest 44 mean 0.0365 past 0.00002`; `translate` (`--seeds 100`): `tested 100 unresolved 94 violated 0 kept: largest 0 mean 0.0000 past 0.00000`.
- Checks: `cargo fmt -p nakkash-raster -- --check`, `cargo clippy -p nakkash-raster -p nakkash-fuzz --tests --no-deps -- -D warnings`, `cargo xtask decisions check` (`433` records, next `D523`), `cargo xtask changelog check --base origin/development` (`38` fragments), and `cargo xtask d18 check` (zero findings on tracked or new files; 2 pre-existing untracked findings in `site/` and `vary/`).
- Local `m827` single-frame renders (`6` frames, `render=4590.18 ms` total, RGB MAE vs reference frames):
  - `f0006` (`frame-00060.png`, uncapped): `0.039399 -> 0.039399` (`+0.000000`).
  - `f0008` (`frame-00084.png`): `0.034307 -> 0.034207` (`-0.000100`).
  - `f0010` (`frame-00108.png`): `0.034209 -> 0.033248` (`-0.000961`).
  - `f0012` (`frame-00132.png`): `0.034584 -> 0.032439` (`-0.002145`).
  - `f0016` (`frame-00180.png`): `0.038718 -> 0.035011` (`-0.003707`).
  - `f0019` (`frame-00216.png`): `0.039095 -> 0.035276` (`-0.003819`).
  - Mean across those 6 frames: `0.036719 -> 0.034930` (`-0.001789`).

**Consequences.** Dense fine-particle systems up to 200,000 live particles draw without premature truncation while staying within 20× total bounding-box overdraw. Giant-particle fuzz and stress scenes stay bounded in both time and memory. All other 197 corpus samples stay below the old 20,000 cap and below 20× overdraw, remaining unchanged.
