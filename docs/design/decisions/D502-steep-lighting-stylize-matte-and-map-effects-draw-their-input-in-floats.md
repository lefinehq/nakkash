### D502. Steep lighting, stylize, matte, and map effects draw their input in floats

**Status:** accepted, 2026-12-26.

**Context.** The fuzz relation `quality` holds a scene drawn `fast` within 2 premultiplied 8-bit levels of `precise` ([D301](D301-fast-quality-rounds-each-8-bit-product-to-the-nearest-level.md), [D364](D364-quality-compares-premultiplied-channels-and-skips-alpha-cuts.md)). Repro `b4797c4a3198` (`star: 29`, `#000000` stroke, `repeater: 0.7`, `fx: [{"light-sweep": 0, "edge-intensity": 5}]`) breaks the rule on frame 0 by 5 levels (`mean: 0.000240`, `past: 1.47e-5`). Without the effect, `fast` and `precise` match identically (`largest: 0`, `mean: 0.0`, `past: 0.0`).

[D397](D397-steep-blending-effects-draw-their-input-in-floats-at-fast-quality.md) and [D497](D497-steep-colour-and-channel-effects-draw-their-input-in-floats.md) extended `Effect::steep()` to blending, colour, channel, and keying effects so their inputs and samples stay in floats at `Quality::Fast`. Eighteen remaining lighting, stylize, matte, noise, echo, and map-driven effects still received 8-bit inputs at `fast`, amplifying half a level of 8-bit rounding through edge highlights, multiplicative brightening, Sobel/directional gradients, alpha thresholding or dilation, straight-channel division, wrap-around noise, super-unit echo weights, or map lookups. Measuring `nakkash probe` (`fast: true`, `level: 2`) before this change showed:

- `light-sweep`: on `b4797c4a3198`, `intensity: 0, edge-intensity: 5` reached `5` (`add`), `5` (`composite`), and `7` (`cutout`); `edge-intensity: 1.5` reached `3`; `edge-thickness: 0.1` reached `6` and `20` reached `4`; `intensity: 5, edge-intensity: 0, reception: "cutout"` reached `5` (`3` at `intensity: 3`). On a coloured `256x256` star (`width: 200`), `edge-intensity: 5` reached `9` and `intensity: 5` `cutout` reached `5`.
- `spotlight`: `intensity: 2` reached `3` in `light-shadow` and `light-add`.
- `vignette`: on a `25°`-rotated dark `240x240` rect (`#202020` fill, `#301010` stroke, `falloff: "frame", midpoint: 0, feather: 0`), `amount: -2` reached `3` and `-5` reached `6`.
- `emboss`: `relief: 3`, `contrast: 2` reached `3` and `contrast: 5` reached `7`.
- `cartoon`: default reached `11`.
- `blob`: self `softness: 20, cut-away: 50` reached `3`, `softness: 0, cut-away: 50` reached `4`, and external map reached `7`.
- `find-edges`: reached `2` on the coloured and white star probes; its 3×3 Sobel kernel sums weighted opposite neighbours across up to two pixels of difference, so rounding can exceed two levels on sharp patterns when `blend < 1.0`.
- `matte-choker`: default reached `7`.
- `roughen-edges`: default reached `4` and `sharpness: 10` reached `112`.
- `minimax`: `radius: 4` reached `5` (`alpha-and-color`) and `11` (`alpha` maximum).
- `median`: `radius: 4` reached `3`.
- `add-noise`: `amount: 0.5, clipping: "off"` reached `227`.
- `echo`: `count: 10` reached `11` (`add`), `10` (`screen`), `8` (`in-back`), and `8` (`in-front`); `count: 2, decay: 5` reached `25` (`maximum`) and `11` (`blend`).
- `displacement-map`: self `100` reached `78`, external `100` reached `210`, external `5` reached `9`, and external `1` reached `9`.
- `image-wipe`: `completion: 0.40, softness: 0` reached `94`, `softness: 0.1` reached `4`, and `0.45, softness: 0.2, property: "hue"` reached `4`.
- `vector-blur`: self `50, map-level: "hue"` reached `4` and external `50, map-level: "hue"` reached `202`.
- `compound-blur`: external `50` reached `7`.
- `lens-blur`: external `50` reached `5`.

**Decision.** Extend `Effect::steep()` ([D397](D397-steep-blending-effects-draw-their-input-in-floats-at-fast-quality.md), [D497](D497-steep-colour-and-channel-effects-draw-their-input-in-floats.md)) with data-driven predicates for these 18 effects (`mix <= 0` still returns `false`, and all existing float-input plumbing in `render.rs` and `reads.rs` is reused unchanged):

1. **`crates/nakkash-raster/src/light_sweep.rs`:** `light_sweep_steep` returns `false` when `width` is non-finite or `<= 1e-6` or both intensities are `<= 0`. With `edge_active = edge_intensity > 0 && edge_thickness > 0`, `cutout` checks `intensity + 3 * edge_intensity > 1`; `add` and `composite` check `edge_active && (intensity.min(1) + 2 * edge_intensity > 1)`.
2. **`crates/nakkash-raster/src/stylize.rs`:**
   - `spotlight_steep`: `render` in `{light-shadow, light-add}` with non-zero cone angle, intensity, and light colour.
   - `vignette_steep`: `amount < -1e-6` with `frame` falloff or `angle-of-view > 1e-4`.
   - `cartoon_steep`: `render != edges`, or `edge-opacity > 0 && edge-enhancement > -100`.
3. **`crates/nakkash-raster/src/emboss.rs`:** `emboss_steep` checks finite non-zero `relief`, `blend < 1`, and `2 * contrast * (1 - blend) + blend > 1`.
4. **`crates/nakkash-raster/src/blur.rs`:**
   - `find_edges_steep`: `blend < 1`.
   - `matte_choker_steep`: `iterations > 0` and either pass is not a no-op (`softness > 0`, `choke != 0`, or `gray-softness < 1`).
   - `minimax_steep`: finite positive `radius`, `operation != minimum`, and `channel` in `{alpha-and-color, alpha}`.
   - `median_steep`: finite positive `radius`.
   - `image_wipe_steep`: `0 < completion < 1` and either effective softness `< 1` or `property != alpha`.
5. **`crates/nakkash-raster/src/roughen.rs`:** `roughen_edges_steep` checks finite positive `border`.
6. **`crates/nakkash-raster/src/noise.rs`:** `add_noise_steep` checks `amount > 0` and `clipping != on`.
7. **`crates/nakkash-raster/src/echo.rs`:** `echo_steep` runs in O(1) via the closed-form geometric series (including `count = 30_000` and capped weights `1e6`): `maximum`/`minimum` check `decay > 1 && weight(intensity, decay, count) > 1`; `blend` checks `decay > 1` and weight sum `> count + 1`; `add`/`screen`/`in-back`/`in-front` check weight sum `> 1`.
8. **`crates/nakkash-raster/src/distort.rs`:** `displacement_map_steep` checks whether either axis has finite non-zero displacement reading a pixel level (`choice < 8`, excluding `full`, `half`, and `off`).
9. **`crates/nakkash-raster/src/vector.rs`:** `vector_blur_steep` checks finite non-zero `amount`.
10. **`crates/nakkash-raster/src/effect.rs`:** `blob` returns `true` (always divides/thresholds/lights its surface); `compound-blur` and `lens-blur` return `true` when `self.input.is_some()` and `amount` is finite and positive.

**Why.** All 18 effects already evaluate in float `Pixels`, so feeding them 8-bit buffers at `fast` quality introduces premature quantization that these operations amplify past the two-level bound. Reusing the existing `Effect::steep()` plumbing eliminates the rounding gain uniformly across normal layers, adjustment layers, external map inputs, and `echo` samples without changing `Quality::Precise` or non-steep `fast` paths.

**Consequences.** `Quality::Precise` is unchanged, so delivered renders and corpus fidelity do not change. On `nakkash probe` (`fast: true`, `level: 2`), `b4797c4a3198` (`5 -> 0`) and all 41 swept configurations across the 18 effects drop to exact `largest: 0`, `mean: 0.0`, `past: 0.0`. `relation-quality-b4797c4a3198` is added with status `fixed` (confirmed reproducing as `open` before this change in release mode). Unit tests cover the new predicates, `Fast` vs `Precise` parity within 1 level across normal layers, an adjustment layer, external map inputs, and `echo` samples, plus `Reads::count` float propagation for `light-sweep`, `displacement-map`, and `compound-blur`.

During `nakkash fuzz calibrate --relation quality --seeds 200`, 199 of 200 seeds passed (126 kept, 73 unresolved, `kept: largest 2 mean 0.0806 past 0.00000`); seed 50 violated (`largest: 21`, `26` on frames 1/13/15) solely inside its text layer `l0`, which carries zero effects and is unrelated to this change.
