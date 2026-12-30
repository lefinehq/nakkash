### D452. Ray-scale overshooting speed handles on spatial motion paths

**Status:** accepted, 2026-12-30.

**Context.** `PathSpan::new` (`crates/nakkash-scene/src/track.rs`) and `in_space` (`crates/nakkash-import/src/eval.rs`) previously constructed spatial motion-path eases directly with `Ease::from_curve(curve, length, seconds)`. For `Curve::Speed { out_speed, out_reach, in_speed, in_reach }`, that sets handle rises to `out_speed * out_reach * seconds` and `in_speed * in_reach * seconds` without bounding them to `[0, length]`. Whenever a handle rise exceeded the path's arc length (`y1 > 1` or `y2 < 0`), the cubic Bézier left `[0, length]` (causing `PathSpan::sample` to extrapolate past the end via `extend`) or shifted earlier along the curve even where `along < length`.

Measured corpus references distinguish ray-scaling along the tangent ray from both unclamped extrapolation and naive Y-clamping:
- In `m713` (`hexagons-column/control-1` and `control-2`, `dt = 44/30 s`, `length = 186 px`, `speed(1992.857143, 0.14, 0, 0.66)`, `y1 = 2.200`), raw handles overshoot up to `s = 1.323` (`-40 px`) and naive Y-clamping predicts `0.5517` (`-11 px`) at `f0014` (`p = 5/44`), whereas ray-scaling predicts `0.6432` vs reference `0.6399` (`+0.40 px`), `0.9039` vs `0.9034` (`+0.06 px`) at `f0012`, `0.9611` vs `0.9639` (`-0.35 px`) at `f0015`, and `0.9928` vs `0.9919` (`+0.11 px`) at `f0013`.
- In `m565` (`shape-layer-3` and `shape-layer-4`, curved path `length = 488.6 px`, `y1 = 1.118`), at `f0004` (`p = 25/29`) the raw curve has not crossed `1.0` (`s = 0.9079`), yet ray-scaling predicts `s = 0.89892`, shifting the cyan dot by `(+2.15, -3.84) px` versus measured reference delta `(+2.07, -3.76) px` (`0.08 px` agreement in both axes).
- In `m544` (`transition/white-2` and `white`, `length = 1093 px`, `y2 = -0.892`), naive Y-clamping misses by `87 px` and `315 px`, while ray-scaling matches `f0005` within `~1 px` (`white-2`: `176.3` vs `175`; `white`: `736.6` vs `735`).

**Decision.** Add `Ease::along_path(curve, length, seconds)` in `crates/nakkash-scene/src/curve.rs` and apply it only to spatial `Curve::Speed` spans:
- For `Curve::Speed`, ray-scale each handle via `path_handle(speed, reach, length, seconds)`:
  - When `0 <= rise <= length` (where `rise = speed * reach * seconds`), keep `(reach, rise)` unchanged.
  - When `rise > length`, scale along the tangent ray by `length / rise`: `(reach * (length / rise), length)` (returning `(0.0, length)` on positive infinite overflow and `(0.0, 0.0)` when `length == 0`).
  - When `rise <= 0` or `rise` is `NaN` / `-inf`, clamp rise to `0.0` while preserving `reach`.
- Use `Ease::along_path` in `PathSpan::new` (`crates/nakkash-scene/src/track.rs`) and `in_space` (`crates/nakkash-import/src/eval.rs`). `PathSpan::sample` keeps `extend` so authored overshooting curves continue to extrapolate.
- In `spatial_split` (`crates/nakkash-import/src/map/keys.rs`), ray-scale `Depth::Straight` `Curve::Speed` along the raw 3D span length over `(next.time - at.time).abs()` via `clamp_along` before sharing speed between the spatial `(x, y)` track and scalar `z` track, keeping both parts on the same normalised cubic.
- Leave non-speed spatial curves (`Curve::Bezier`, `Curve::Shaped`, `Curve::Spring`, …) and non-spatial scalar `Segment::Components` tracks unchanged (`Ease::from_curve`).

**Why.** Scaling a handle along its tangent ray preserves the keyframe's exact speed (`dy/dt = length / (reach' * seconds) = speed`) while landing its control ordinate on `length`. Because both control ordinates of `(0, out.1, length - into.1, length)` then lie in `[0, length]`, the convex hull guarantees the arc-length ease stays both bounded in `[0, length]` and monotonically non-decreasing everywhere on `[0, 1]`. Restricting the clamp to spatial `Curve::Speed` keeps authored `Curve::Bezier`/`Spring` spatial overshoot and scalar value-graph overshoot (for example wiggle between equal values) intact.

**What is verified.**
- Unit tests in `crates/nakkash-scene/tests/unit/curve.rs`, `crates/nakkash-scene/tests/unit/track.rs`, `crates/nakkash-import/tests/unit/eval.rs`, and `crates/nakkash-import/tests/unit/map/keys.rs` verify outgoing, incoming, and simultaneous ray-scaling with preserved keyframe velocity, monotonicity and `[0, length]` bounds, edge cases (`length == 0`, negative speed, infinite speed), unchanged `Curve::Bezier` spatial overshoot and scalar `Curve::Speed` overshoot, and synchronised 3D `Depth::Straight` splitting (`nakkash-scene`: 761 passed; `nakkash-import`: 1,705 unit + 11 fixtures + 3 import passed, 7 ignored).
- `cargo clippy -p nakkash-scene -p nakkash-import -p nakkash-engine --tests --no-deps -- -D warnings` passed.
- `cargo test -p nakkash-fuzz --test cases --release` passed.
- None of the scenes in `crates/nakkash-format/tests/compat/` contain spatial `Curve::Speed` overshoot. (`cargo test -p nakkash-engine --test compat` stops only at the pre-existing missing `compat__v1__media-alpha.snap` from D446.)
- Local before/after single-frame renders (RGB MAE vs reference, `big>0.08` share):
  - `m713`: `f0012` `0.015406 → 0.009219` (`-0.006187`, `1.73% → 0.82%`), `f0013` `0.012105 → 0.009108` (`-0.002997`, `1.23% → 0.78%`), `f0014` `0.016247 → 0.009249` (`-0.006997`, `1.92% → 0.87%`), `f0015` `0.014628 → 0.009201` (`-0.005427`, `1.68% → 0.86%`), `f0016` `0.011767 → 0.009963` (`-0.001803`, `1.49% → 1.19%`); `f0011` unchanged (`0.009145`).
  - `m565`: `f0004` `0.005195 → 0.005138` (`-0.000057`, `0.79% → 0.77%`); `f0003` (`0.002677`) and `f0005` (`0.011426`) unchanged.
  - `m544`: `f0005` `0.015254 → 0.003835` (`-0.011419`, `1.88% → 0.40%`); `f0004` (`0.003097`) and `f0006` (`0.005256`) unchanged.

**Consequences.** Spatial motion paths authored with fast `Curve::Speed` handles no longer extrapolate past their endpoints or drift early on curved spans, and split 3D straight moves stay synchronised between `(x, y)` and depth. Non-speed spatial eases and scalar value-graph tracks keep their existing behaviour.
