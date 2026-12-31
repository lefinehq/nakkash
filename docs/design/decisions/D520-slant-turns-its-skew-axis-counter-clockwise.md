### D520. Turn slant's skew-axis counter-clockwise

**Status:** accepted, 2026-12-30.

**Context.** `nakkash_format::property::slant(skew, axis)` (`crates/nakkash-format/src/property.rs`), shared by shape groups (`crates/nakkash-scene/src/shape.rs`) and text animators (`crates/nakkash-scene/src/animate.rs`), conjugated the horizontal skew by `turn * skew(lean, 0.0) * turn.inverse()` (`R(+axis) · skewX(−tan skew) · R(−axis)`), turning `skew-axis` clockwise. By contrast, `nakkash_format::property::shear(skew, axis)` immediately below it already conjugated by `turn.inverse() * skew(0.0, k) * turn` (`R(−axis) · skewY(tan skew) · R(+axis)`), calibrated against three transform-effect reference cases (`SK1`), even though its doc comments and several `skew-axis` descriptions still said "clockwise".

Because `R(+θ) · K · R(−θ)` equals `R(−θ) · K · R(+θ)` at both `θ = 0°` and `θ = 90°`, existing unit tests (`property.rs`, `shape.rs`, `animate.rs`) and `compat/v1/text-skew.json` (`skew-axis: 90`) never distinguished the two senses. In the corpus, `m756` (`T06`) uses two text animators with `skew: 70` and non-right-angle axes (`−234°` entrance, `+120°` exit). Comparing local frame renders against reference frames exposed large geometric misalignment at `f0002` (`fr=15`), `f0003` (`fr=30`), and `f0010` (`fr=135`), while conjugating by `turn.inverse() * skew(lean, 0.0) * turn` dropped content error sharply across all three animated frames and matched every glyph outline.

**Decision.**
- Change `nakkash_format::property::slant` to return `turn.inverse() * kurbo::Affine::skew(lean, 0.0) * turn`, matching `shear`'s counter-clockwise `skew-axis` convention.
- Leave `shear`'s implementation unchanged.
- Correct the `skew-axis` doc comments and prose in `crates/nakkash-format/src/property.rs`, `crates/nakkash-format/src/item.rs`, `crates/nakkash-raster/src/effect.rs`, `crates/nakkash-scene/src/animate.rs`, and `docs/design/scene-format.md` from "clockwise" to "counter-clockwise", and record belief `W2` in `docs/design/aep-evidence.md`.
- Add non-right-angle (`45°`, `−45°`, and partial-amount `60° × 0.75 = 45°`) unit tests for `slant`, `shear`, shape groups, and text animators, and update `reference__the_scene_catalogue.snap` (3 doc strings) and `compat__v1__skews.snap` (frames 11 and 23, where the group animates `skew-axis: 0 -> 45`).

**Why.** Both `slant` and `shear` measure `skew-axis` counter-clockwise from the horizontal axis in screen coordinates (`R(−axis) · K · R(+axis)`). At `0°` and `90°` the change is mathematically identical, so only non-right-angle axes change. On `m756`, `R · slant_ccw(skew, axis) · S` with scaled `skew-axis` beats the clockwise conjugation (`f0002`: `0.02809` vs `0.09156`; `f0010`: `0.03000` vs `0.08072`) and beats reversing transform order (`slant_ccw · R · S`: `0.05591` / `0.05923`). Across all 198 corpus projects, `m756` is the only sample with a non-zero shape-group or text-animator `skew` paired with a non-zero `skew-axis`.

**What is verified.**
- Unit tests: `nakkash-format` (`931` lib + `1` defaults + `1` example_scene + `1` reference + `2` doc passed), `nakkash-scene` (`767` passed), `nakkash-raster --lib effect` (`75` passed, including all 72 `SK1` transform-effect probe points), and `nakkash-fuzz --test cases --release` (`1` passed).
- Snapshots: `reference__the_scene_catalogue.snap` updated only on the 3 `skew-axis` `doc` strings; `compat__v1__skews.snap` kept frame 0 (`aa9449f71ad2a06d`) unchanged and updated frames 11 (`b352958b542a1672 → e8500eab437b327a`) and 23 (`5b88591d23a11d3c → 06b67aa207ef13b8`). Every other compat scene, including `text-skew`, passed unchanged (aside from the pre-existing missing `compat__v1__media-alpha.snap` from D513).
- Checks: `cargo fmt -p nakkash-format -p nakkash-scene -p nakkash-raster -- --check`, `cargo clippy -p nakkash-format -p nakkash-scene -p nakkash-raster -p nakkash-engine --tests --no-deps -- -D warnings`, `cargo xtask decisions check`, `cargo xtask changelog check --base origin/development`, and `cargo xtask d18 check` (zero findings on tracked or new files; 2 pre-existing untracked findings in `site/` and `vary/`).
- Local before/after single-frame renders on `m756` (`T06`, RGB content MAE over `max > 0.02`, full MAE):
  - `f0002` (`fr=15`, `0.50 s`): `0.09156 → 0.02809` (`-0.06347`, `-69.3%`; full `0.00159 → 0.00048`).
  - `f0003` (`fr=30`, `1.00 s`): `0.02684 → 0.02286` (`-0.00398`; full `0.00108 → 0.00092`).
  - `f0010` (`fr=135`, `4.50 s`): `0.08072 → 0.03000` (`-0.05072`, `-62.8%`; full `0.00195 → 0.00073`).
  - `f0004..f0009` (static): unchanged (`0.02139..0.02149`); `f0001` and `f0011` empty (`0.00000`).
  - Mean all (11 frames): `0.02979 → 0.01905` (`-0.01074`); mean settled (5 frames): `0.02899 → 0.01885` (`-0.01014`).
- `m847` (`Snow LT maincomp`) stores 8 shape-group `skew` values, all with `skew-axis` omitted (`0`).

**Consequences.** Shape groups and text animators with non-right-angle `skew-axis` now match the transform effect's axis convention and reference renders. Axis values of `0°` and `90°` and all `transform` effect renders are unchanged.
