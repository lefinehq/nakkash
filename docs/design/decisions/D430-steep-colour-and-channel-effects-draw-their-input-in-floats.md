### D430. Steep colour and channel effects draw their input in floats

**Status:** accepted, 2026-12-25.

**Context.** The fuzz relation `quality` holds a scene drawn `fast` within 2 premultiplied 8-bit levels of `precise` ([D301](D301-fast-quality-rounds-each-8-bit-product-to-the-nearest-level.md), [D364](D364-quality-compares-premultiplied-channels-and-skips-alpha-cuts.md)). Repro `5cb36073ca99` (`{"ellipse":[0,0]}` `#000000` group + `star:28` + `wiggle-paths:10` + `#FFFFFF` + `repeater:4, start-opacity:0`, `fx: [{"brightness-contrast": 0, "anim": {"brightness": [[1, -0.32]]}}]`) breaks the rule on frame 0 by 5 levels (`mean: 0.001620`, `past: 1.81e-6`). Without the effect, `fast` and `precise` stay within 1 level (`mean: 0.001612`, `past: 0.0`).

[D397](D397-steep-blending-effects-draw-their-input-in-floats-at-fast-quality.md) extended `Effect::steep()` to seven blending effects (`composite-original`, `solid-composite`, `four-color`, `grid`, `fractal-noise`, `inner-shadow`, and `glow`), drawing their inputs in floats at `Quality::Fast`. Pointwise colour, channel, and keying effects were not checked, so `Painter::content`, `Painter::pinned`, `Painter::filter`, `Painter::space`, and `drawn_sample` still rasterised their inputs to 8 bits before running them. Two distinct mechanisms amplify half a level of 8-bit input rounding past 2 levels:

1. **Slope above 1, discontinuities, or hue/saturation singularities near grey.** Measuring `nakkash probe` (`fast: true`, `level: 2`) on `5cb36073ca99`'s geometry (and a coloured variant using `#00FF80` / `#808080` or dark `#000000` fills where needed):
   - `brightness-contrast`: `-0.32` (`5`), `-1.50` (`58`), `-1.00` (`30`), `-0.50` (`9`), `-0.20` (`3`), `+1.50` (`3`), `+1.50` + `contrast: 1.0` (`4`), `legacy` `contrast: 0.5` (`3`), `legacy` `contrast: 1.0` (`102`)
   - `levels`: `gamma: 0.2` (`5`), `gamma: 2` on dark (`12`), `gamma: 5` on dark (`50`), narrow `0.45..0.55` (`15`), threshold `0.5..0.5` (`222`)
   - `exposure`: `+3` (`8`), `gamma: 3` (`41`), `gamma: 0.2` (`5`), linear `offset: -0.49` (`10`)
   - `curves`: steep RGB step (`75`)
   - `posterize`: `4` (`34`), `2` (`222`)
   - `color-threshold`: `0.5` (`222`)
   - `hue-saturation`: `saturation: +1` (`134`)
   - `tritone`: `#000000` / `#FFFFFF` / `#000000` (`3`)
   - `toner`: `pentone` (`4`)
   - `black-white`: `reds: 3.0, greens: -2.0` (`3`)
   - `broadcast-colors`: `key-out-unsafe` (`7`)
   - `remove-color-matting`: white background (`4`)
   - `color-key`: hard (`71`), `match: hue` (`68`), `softness: 0.05` (`5`)
   - `extract`: hard (`112`), `softness: 5` (`26`)
   - `color-cycle`: `repetitions: 10` (`219`), `phase-from: hue` (`68`), `interpolate: off` (`223`)
   - `channel-combiner`: `hue` (`68`), `yuv-to-rgb` (`4`)
   - `shift-channels`: `red-from: hue` (`68`)
   - `set-matte`: composite `hue` (`34`)
2. **Raising faint alpha.** Because `Image` stores premultiplied RGBA8, raising a near-zero alpha exposes `r / a` quantization amplified across channels:
   - `levels`: `channel: alpha, gamma: 2` (`10`), `output-black: 0.5` (`64`)
   - `curves`: alpha `0 -> 0.5` (`63`)
   - `invert`: `channel: alpha` (`127`)
   - `shift-channels`: `luminance` (`191`), `full` (`127`)
   - `channel-combiner`: `solid-alpha: on` (`127`), `to: alpha` (`191`)
   - `set-matte`: non-composite `luminance` (`191`), non-composite `full` (`127`)

In addition, `Painter::space` and `Painter::drawn_sample` (for `echo` and `time-displace`) still called 8-bit painters even when `effect.steep()` or `in_floats` was true, and `Reads::count` did not propagate `effect.steep()` into `effect.input()` layers.

**Decision.** Extend `Effect::steep()` ([D397](D397-steep-blending-effects-draw-their-input-in-floats-at-fast-quality.md)) with exact, data-driven predicates for all 19 pointwise colour, channel, and keying effects (`mix <= 0` still returns `false`, and non-expansive/at-rest settings keep returning `false`):

1. **`crates/nakkash-raster/src/colour.rs`:**
   - `brightness-contrast`: `Curved` returns `true` when `darken && power > 1` (infinite slope at both ends) or when the product of the S-curve and brighten maximum slopes exceeds `1.0`; `Legacy` returns `true` when `|slope| > 1.0` or non-finite.
   - `levels`: returns `true` when alpha is raised (`output-black > 0`, `input-black < 0`, `gamma > 1`, degenerate span, `output-white > input-white`, or inverted output) or when `(out_span / in_span) / gamma > 1.0` (with non-zero output span and positive gamma).
   - `exposure`: returns `true` on non-finite parameters, `gamma <= 0`, `scale > 1`, `gamma != 1`, or linear `offset != 0`.
   - `curves`: fast-paths empty identity curves to `false`; otherwise checks if the alpha LUT rises above identity (`lut[0] > 0` or `lut[i] > i/255 + 1e-6`) or any composed channel (`rgb` times `red`/`green`/`blue`, or `alpha`) has step slope exceeding `1.0 + 1e-4`.
   - `posterize`: `levels < 255.0`.
   - `color-threshold`: `blend < 1.0`.
   - `hue-saturation`: `Adjust` checks `saturation > 0.0 || turn.rem_euclid(1.0) != 0.0`; `Colorize` checks `(1.0 + saturation) * (1.0 - |lightness|) > 1.0`.
   - `tritone`: `2.0 * (1.0 - blend) * max_seg > 1.0` across the two segments.
   - `toner`: `false` for `duotone`/`solid`; `4.0 * (1.0 - blend) * max_seg > 1.0` for `pentone`; `2.0 * (1.0 - blend) * max_seg > 1.0` for `tritone`.
   - `black-white`: any channel share outside `0.0..=1.0`.
   - `invert`: modifies alpha with `blend < 1.0`.
   - `broadcast-colors`: `key-out-unsafe` or `key-out-safe`.
   - `remove-color-matting`: always `true` (un-premultiplies by `1 / a`).
2. **`crates/nakkash-raster/src/key.rs`, `extract.rs`, `cycle.rs`, `channel.rs`:**
   - `color-key`: `tolerance < 1.0` and (`match == hue`, `softness <= 0.0`, or `2.0 / (SOFTNESS_REACH * softness) > 1.0`).
   - `extract`: either kept edge lies inside `(0, 255)` with softness below `255.0`.
   - `color-cycle`: `blend < 1.0` and non-smooth interpolation, `|repetitions| > 1.0`, hue/saturation input or replacement, or any curve segment (including the closing wrap) with `(|dy| / span) * |repetitions| * (1.0 - blend) > 1.0`.
   - `shift-channels`: alpha source is neither `alpha` nor `off`, or any channel reads `hue` or `saturation`.
   - `channel-combiner`: `solid-alpha` is `on`, `from` is `rgb-to-hls` / `hls-to-rgb` / `yuv-to-rgb` / `hue` / `saturation` / `saturation-alpha`, or scalar `from >= 5` targets `lightness` / `alpha` / `hue` / `saturation` / `alpha-only` / `hue-only`.
   - `set-matte`: `composite` is `off` or `channel` reads `hue` or `saturation`.
3. **Input and sample float propagation (`crates/nakkash-raster/src/render.rs`, `reads.rs`):**
   - `Painter::space` computes `input_floats = self.floats() || effect.steep()`, uses `in_floats` / `drawn_alone_surface_in_floats` when drawing inputs at `fast`, and passes `input_floats` to `Reads::drawn`.
   - `apply_layer_effect`, `apply_echo_surface`, `apply_time_displace_surface`, and `drawn_sample` thread `in_floats` (`content_floats` from `content`, `self.floats() || after_steep` from `pinned`, `self.floats() || steep` from `filter`).
   - `Reads::count` passes `inner_floats || effect.steep()` for each `effect.input()`.

**Why.** All 19 effects already compute in float `Pixels`, so feeding them an 8-bit buffer adds avoidable rounding error that steep slopes, discontinuities, hue/saturation singularities, and alpha lifts amplify. Extending the existing [D397](D397-steep-blending-effects-draw-their-input-in-floats-at-fast-quality.md) predicate and float-input plumbing eliminates every failure uniformly while keeping `Quality::Precise` and non-steep `fast` paths untouched.

**Consequences.** `Quality::Precise` is unchanged, so delivered renders and corpus fidelity do not change. On `nakkash probe` (`fast: true`, `level: 2`), `5cb36073ca99` and all 46 swept configurations across the 19 effects drop to exact `largest: 0`, `mean: 0.0`, `past: 0.0`. `relation-quality-5cb36073ca99` is added with status `fixed` (reproducing as `open` before this change in release mode). Unit tests cover the new predicates, `Fast` vs `Precise` parity within 1 level across all 19 effects plus adjusting layers and external `set-matte` inputs, and `Reads::count` float propagation for steep effect inputs. `render::tests::precise_grades_keep_the_floats_effects_made` now compares against an explicitly 8-bit-quantized `dim_ramp` image because steep `exposure: 4.0` preserves float precision at `Quality::Fast` too.
