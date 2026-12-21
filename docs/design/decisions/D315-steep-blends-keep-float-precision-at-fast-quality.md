### D315. Steep blends keep float precision at `fast` quality

**Status:** accepted, 2026-12-21.

**Context.** [D274](D274-a-layer-laid-by-a-steep-blend-is-drawn-in-floats.md) marked `linear-light` as steep (`slope: 2.0`) so layers laid by it draw their body in floats even at `--quality fast`. [D310](D310-fast-quality-lays-a-blend-in-floats-and-rounds-it-once.md) moved every non-`normal` blend mix and compose in the 8-bit pipeline into floats rounded once, and noted that the remaining modes with high colour or backdrop slopes (`color-dodge`, `color-burn`, `hue`, `saturation`, `color`, `luminosity`) still amplified 8-bit rounding past two levels.

Measuring the finite-difference source (`slope`) and backdrop (`below_slope`) sensitivity across all 23 blend modes gives:

- Source slopes above 1: `color-dodge` (`∞`, as `s -> 1`), `color-burn` (`∞`, as `s -> 0`), `hue` (`∞`, as `sat(s) -> 0`), `luminosity` (`8.9`), `color` (`5.3`), `hard-light` (`2.0`), and `linear-light` (`2.0`).
- Backdrop slopes above 4 (where half a level of 8-bit backdrop rounding can exceed two levels): `color-dodge` (`∞`), `color-burn` (`∞`), `saturation` (`∞`, as `sat(b) -> 0`), `color` (`5.4`), `hue` (`5.3`), and `luminosity` (`5.3`). `overlay` (`2.0`) and `soft-light` (`4.0`) stay within two levels.

Routing a plain steep layer through `alone_in_floats()` into an 8-bit pixmap before blending would still quantize the layer to 8 bits and leave 50–175 level errors on `color-dodge`, `color-burn`, and `hue`.

**Decision.**

1. `BlendSpec` records both `slope` and `below_slope` in `BLEND_MODES` (`crates/nakkash-raster/src/blend.rs`). `BlendMode::steep()` stays `slope > 1.0`, and `BlendMode::steep_below()` tests `below_slope > 4.0`. `BlendMode::laid_in_floats()` is unchanged.
2. On `Painter`, `precise_ctx` switches the active `RenderContext` render to `RenderMode::OptimizeQuality` (float pipeline) for the current batch whenever a steep layer or a steep-backdrop blend is pushed or flushed onto the canvas, then clears back to `false` on reset. `steep_depth` tracks open steep layers in `self.ctx` so their children evaluate `Steps::of` and `holds_own` with float precision.
3. At `fast` (`!floats`), `laid_in_floats` also floats a steep layer when its body makes pixels or its `grid_reach` is unbounded, so effected, masked, and projected steep layers draw their body in floats. `widened`, `projected`, and `solid` pass `in_floats = self.floats() || blend.steep()` to their sub-painters. `Painter::filter` draws `below` in floats when a steep adjusting layer blends over it. `lay_drawn` lays steep layers on the float canvas and sets `precise_ctx` for `steep_below` modes.
4. `Reads` includes `floats: bool` in its cache key and propagates steep-layer and steep-adjusting-layer float status while counting uses, so 8-bit and float draws of the same identity never collide.

**Why.** Plain steep layers stay inside the float render context instead of round-tripping through an 8-bit pixmap, preserving fractional values through `color-dodge`, `color-burn`, `hue`, `hard-light`, `color`, and `luminosity` mixes. Non-steep batches return to the 8-bit `fast` pipeline right after the batch flushes, so scenes without steep blends keep their fast path.

**Consequences.** `Quality::Precise` is unchanged (every painter is already float), so reference and corpus renders do not change. At `fast`, plain `color-dodge`, `color-burn`, `hard-light`, `hue`, `color`, `luminosity`, and `saturation` (over near-grey anti-aliased backdrops) match `precise` exactly (0 levels) on the new unit sweeps, while steep adjusting layers (due to `draw_pixels`'s 8-bit pixmap round-trip over the background), effected, masked, projected, and translucent-fill-child steep layers stay within 1 level. Shared nodes drawn in both normal and steep layers cache separately without `NAKKASH_VERIFY_HITS=1` mismatches.
