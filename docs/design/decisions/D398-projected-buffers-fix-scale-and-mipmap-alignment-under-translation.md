### D398. Projected buffers keep perspective scale and mipmap alignment invariant under translation

**Status:** accepted, 2026-12-25.

**Context.** Fuzz repro `770b1bf2e5f3` (`relation translate`, a `316x80` composition holding a `3d: true` stroked star tilted `rotate-x: -9`) differed by `2` levels (`mean 0.008185`, `past 0.000372`) when shifted by `(3, 2)` px. Probing sibling projected and perspective-pinned layers showed the same root fault reached far wider: a tilted rotated `200x200` rect (`35` levels), a `0.5x` scaled composition (`39`), a flat root `swivel-tilt` (`8`), an extruded 3D solid (`13`), a lit 3D rect (`15`), an `Extent::Everywhere` `grid` layer (`36`), a camera-crossing `rotate-x: -85` plane (`44`), and even a plane whose buffer scale stayed capped at `MAX_SCALE` (`44`).

`Plan::made` (`crates/nakkash-raster/src/projected.rs`) had two viewport-dependent choices:

1. **Continuous scale from the clipped viewport.** Buffer `scale` was taken from `probes(seen)` after clipping the layer to the canvas (`[-MARGIN, w + MARGIN] x [-MARGIN, h + MARGIN]`). Under perspective, shifting the viewport slides the clipped near edge along the tilted plane, drifting `most` continuously (e.g., `1.0360 -> 1.0349` on `770b1bf2e5f3`, `1.2457 -> 1.2369` on `rect 200x200 rot:35 rx:-60`), shifting rasterisation density and subpixel phase across the whole buffer. `room / region.width()` and `room / region.height()` likewise depended continuously on the clipped `region`.
2. **Mipmap block parity on the buffer origin.** When not snapped to `on_canvas_grid`, `region.x0` and `region.y0` snapped only to single buffer pixels (`(v * scale).floor() / scale`). Because `Chain::halved()` builds mip level `k` from `2^k x 2^k` blocks anchored at buffer pixel `(0, 0)`, shifting an origin by an integer not divisible by `2^k` regroups every mipmap level `k >= 1` even when `scale` is constant. Rebuilding `local` through `scale * (-ox / scale)` also introduced 1-ULP divide-then-multiply drift for non-binary `scale`.

**Decision.** In `Plan::made`:

- Keep `Density::Exactly` and all-affine `Density::AtLeast` plans unchanged so `px_for_px`, [D76](D076-a-composition-is-drawn-at-the-size-it-lands-at.md), [D122](D122-an-uncollapsed-composition-is-drawn-on-its-own-px-and.md), flat `whole_box`, `slant`, and unrotated 3D layers stay bit-identical.
- For perspective `Density::AtLeast` plans, when `extent` is a finite `Extent::Box(b)` wholly in front of the camera (`w > 0` at every corner) and its full-box buffer fits within `MAX_SIDE` and `MAX_BOX_PIXELS` (`4096 x 4096`), take `scale` from `probes(box)` instead of the clipped `seen` polygon.
- Otherwise (unbounded `Extent::Everywhere`, camera-crossing boxes, or oversized boxes), quantize the clipped `scale` to powers of two (`ceil_pow2(raw).min(MAX_SCALE)`, falling back to `floor_pow2(cap)` when capped by `room`).
- When not using `on_canvas_grid`, align `(ox, oy)` to `2^L` buffer pixels where `L = max_mip_level(maps, &seen, scale, filter).min(MAX_ALIGN_LEVEL)` (`MAX_ALIGN_LEVEL = 6`, up to 64 px), halving `step` down to `1` only if needed to keep sides within `MAX_SIDE`. For every pixel shared by original and shifted views, its read mip level `c <= min(L_1, L_2)` divides both origins, so `ox_2 - ox_1` is an exact multiple of `2^c`. Build `local` directly as `Affine::new([scale, 0.0, 0.0, scale, BORDER - ox, BORDER - oy])`.

**Why.** Fixing perspective buffer scale independently of viewport clipping and aligning buffer origins to the coarsest mipmap block grid removes both sources of translation non-invariance uniformly for `Filter::Footprint` and `Filter::Box` (`Plan::pinned`) without tolerances, special cases, or extra sampling cost.

**Consequences.** `relation-translate-770b1bf2e5f3` is added with status `fixed` (reproducing as `open` before this change), alongside five unit tests in `crates/nakkash-raster/tests/unit/projected.rs`. Every probed perspective and mipmap case stays invariant under whole-pixel translations. Full-box scale is bounded by `MAX_BOX_PIXELS`, and origin alignment adds at most `2^MAX_ALIGN_LEVEL - 1` (`63`) buffer pixels along each origin edge.
