### D310. `fast` lays a blend in floats and rounds it once

**Status:** accepted, 2026-12-21.

**Context.** The fuzz relation `quality` holds a scene drawn `fast` within 2 levels of the same scene drawn `precise` ([D226](D226-fast-quality-rounds-each-8-bit-product-to-the-nearest-level.md)). Two repros from the campaigns at `389f4f90` and `18f8e017` break it by 3 levels on 2 and 4 edge px:

- `6c3989a02350`: text with a stroke, laid by `difference` at 90 % over a teal background.
- `c07b9128f363`: a stroked and filled shape under a repeater, laid by `saturation`.

Both are within 2 levels with the layer laid by `normal`. At `fast`, the 8-bit rasteriser lays a layer that blends by a mode other than `normal` in two steps. The mix of the layer's colour with the backdrop is rounded to a level, and the compose onto the backdrop is rounded again. The published u8 mixes (multiply, screen, overlay, darken, lighten, hard-light, difference, exclusion) also round each product inside the mix. The other modes go through floats for the mix alone. `normal` has no mix step, so it pays one rounding fewer. A mode whose result moves twice as far as the layer's alpha (`difference`, measured 1.98 levels per level) or colour (`hard-light`, 2.0) makes the extra rounding show.

**Decision.** At `fast`, the rasteriser lays every mode but `normal` in floats from the 8-bit layer and backdrop: the float pipeline's mix and compose, lerped by the coverage mask when there is one, then rounded to the nearest level once (`vendor/vello_cpu/src/fine/lowp/blend.rs`, `mix_and_compose`). The u8 mixes are removed. `precise` is not touched.

**Why.** The layer and backdrop are 8-bit at `fast` either way, so the only rounding left that `normal` does not pay is the one in the laying itself. Rounding once is what D226 asks of each product. Drawing these layers in floats instead would cost a float painter per blended layer and take away what `fast` is for. The float mix is already the path for seven of the modes, so the cost is per px of a blended layer only.

**Consequences.** `precise` draws exactly as before, so the corpus does not change. At `fast`, a layer laid by a mode other than `normal` is up to a level closer to `precise`: on the two repros, px more than a level apart fall from 245 to 70 and from 33 to 18. Both repros are fuzz cases `relation-quality-<id>` with status `fixed`, and both replay as open without the change. The vendored test `a_blended_px_is_the_float_pipelines_rounded_once` sweeps all 15 mixes over premultiplied px of every alpha, with and without a mask. It also covers the inputs that made the u8 mixes wrap.

This does not hold modes whose slope is far above 1. Measured per level of the layer: `color-dodge` 80 levels in colour and 123 in alpha, `color-burn` 120, `hue` 150, `color` about 5 and `luminosity` about 8. With those modes the layer's own 8-bit rounding shows, and a faint `color-dodge` edge is still 3 levels apart. That is the case of [D274](D274-a-layer-laid-by-a-steep-blend-is-drawn-in-floats.md), which today draws in floats only the steep modes that the float canvas lays.
