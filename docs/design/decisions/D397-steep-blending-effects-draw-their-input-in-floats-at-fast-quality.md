### D397. Steep-blending effects draw their input in floats at `fast` quality

**Status:** accepted, 2026-12-25.

**Context.** The fuzz relation `quality` holds a scene drawn `fast` within 2 premultiplied 8-bit levels of `precise` ([D301](D301-fast-quality-rounds-each-8-bit-product-to-the-nearest-level.md), [D364](D364-quality-compares-premultiplied-channels-and-skips-alpha-cuts.md)). Repro `4ed1167a21a5` (a `normal`-blended text layer with a word-range `scale`/`stroke` animator and `fx: [{"composite-original": "color-dodge"}]`) breaks the rule on frame 5 by 4 levels (`mean: 0.000127`, `past: 3.98e-6`). Without the effect, `fast` and `precise` stay within 1 level (`mean: 0.000085`).

[D274](D274-a-layer-laid-by-a-steep-blend-is-drawn-in-floats.md) and [D315](D315-steep-blends-keep-float-precision-at-fast-quality.md) already draw a layer's body (or an adjusting layer's backdrop) in floats at `Quality::Fast` when `layer.blend` is steep. However, effects that blend, threshold, or combine pixels derived from the layer itself (`composite-original`, `solid-composite`, `four-color`, `grid`, `fractal-noise`, `inner-shadow`, and `glow`) were not checked: `Painter::content`, `Painter::pinned`, `Painter::filter`, and `Reads::count` still rasterised their inputs into 8-bit buffers before converting to float `Pixels` to run the effect. Sweeping those effects on `4ed1167a21a5`'s text layer measured errors well past 2 levels:

- `glow color`: 106 (also 106 on an adjusting layer; 102 with `threshold: 0`)
- `composite-original hard-mix`: 78
- `grid color-burn`: 32 (31 on an adjusting layer); `grid color`: 3
- `inner-shadow color-burn`: 16; `inner-shadow color-dodge`: 3
- `four-color color-burn`: 6; `four-color color-dodge`, `four-color color`: 3
- `composite-original vivid-light`, `glow color-dodge`: 5
- `composite-original color-dodge`, `color-burn`, `linear-burn`, `fractal-noise color-burn`: 4
- `composite-original multiply`, `add`, `linear-light`, `alpha-add`, `glow add` (`threshold: 0.6`), `glow threshold=0 op=color-dodge`, `fractal-noise color-dodge`, `solid-composite luminosity`: 3

**Decision.** Propagate blend and effect steepness to effect input painters at `Quality::Fast`:

1. Expose `BlendMode::slope` and `BlendMode::below_slope` (`crates/nakkash-raster/src/blend.rs`), keeping `steep()` and `steep_below()` unchanged.
2. Add `Operation::over_slope`, `Operation::under_slope`, `Operation::steep_self`, and `composite_original_steep(mode, rgb_only)` (`crates/nakkash-raster/src/composite.rs`). Self-blends count `copy`/`darken`/`lighten` (and `in-front`/`behind` when `rgb-only` is `on`) as non-steep, and the remaining modes (including `linear-burn`, `vivid-light`, `pin-light`, `hard-mix`, `alpha-add`, and `premultiplied-over`) as steep.
3. Add `Effect::steep(&self) -> bool` (`crates/nakkash-raster/src/effect.rs`), returning `false` when `mix <= 0`, and checking the seven blending effects from their parameter indices:
   - `composite-original`: `opacity > 0` and `composite_original_steep(mode, rgb_only)`.
   - `solid-composite`: `source-opacity > 0`, `opacity > 0`, and `over_slope() > 1`.
   - `four-color`, `grid`, `fractal-noise`, `inner-shadow`: `opacity > 0` and `under_slope() > 1`.
   - `glow`: `intensity > 0` and (`threshold > 0`, `intensity > 1`, or not `glow-only` with `steep_self()`).
4. Draw steep-effect inputs in floats at `Quality::Fast` (`crates/nakkash-raster/src/render.rs`, `crates/nakkash-raster/src/reads.rs`):
   - `Painter::content` passes `content_floats = self.floats() || summed || steps.on_pixels.iter().any(Effect::steep)` to `Reads::drawn` and uses `alone_in_floats()` when elevated at `fast`.
   - `Painter::pinned` calls `laid_lit` with `self.floats() || after.iter().any(Effect::steep)` and draws `original` via `drawn_alone_surface_in_floats` when any effect is steep at `fast`.
   - `Painter::filter` draws `below` via `drawn_alone_surface_in_floats` when `filter.blend.steep()` or any effect in `filter.effects` is steep.
   - `Reads::count` includes `Effect::steep` in `steep_adjust` and propagates `steep_fx = !layer.adjust && layer.effects.iter().any(Effect::steep)` to `layer.children` (guarding `!layer.adjust` because an adjusting layer's children are its region mask rather than its floated effect input).

**Why.** Pixel effects already run in float `Pixels`, so feeding them an 8-bit rasterised buffer only adds premature quantization that steep blends, binary thresholds, and self-composites amplify. Extending the existing [D274](D274-a-layer-laid-by-a-steep-blend-is-drawn-in-floats.md)/[D315](D315-steep-blends-keep-float-precision-at-fast-quality.md) float-input path through `Effect::steep()` fixes all seven effects uniformly with zero changes to non-steep fast paths or `Quality::Precise`.

**Consequences.** `Quality::Precise` is untouched (`self.floats()` is already `true`), so delivered frames and corpus fidelity do not change. On `nakkash probe` (`fast: true`, `level: 2`), every single tested case above drops to `largest: 0`, `mean: 0.0`, `past: 0.0` (including `4ed1167a21a5`: `4 -> 0`, `glow color`: `106 -> 0`, `adjust: glow color`: `106 -> 0`, `composite-original hard-mix`: `78 -> 0`, `grid color-burn`: `32 -> 0`, `adjust: grid color-burn`: `31 -> 0`, `inner-shadow color-burn`: `16 -> 0`, `four-color color-burn`: `6 -> 0`, `fractal-noise color-burn`: `4 -> 0`, `solid-composite luminosity`: `3 -> 0`), and `3d: composite-original color-dodge` is `largest: 1`. The five intentionally non-steep `composite-original` modes (`in-front`, `behind`, `copy`, `darken`, `lighten`) stay at `largest: 1`.

`relation-quality-4ed1167a21a5` is committed with status `fixed`. Unit tests cover `Effect::steep()` across all seven effects, `Fast` vs `Precise` parity within 1 level across normal, adjusting, and pinned layers, shared-node cache separation under `Reads`, and `Reads::count` float propagation.
