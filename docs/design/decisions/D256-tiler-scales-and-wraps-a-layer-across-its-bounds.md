### D256. Add `tiler` effect scaling and wrapping a layer seamlessly across its bounds

**Context:** Projects using tile-scaling (`CC Tiler`) scale a layer about a centre point and repeat
it seamlessly across its bounds, optionally blending back with the original. It is the sole
remaining gap on `m545` and `m736` (and appears in `m735`).

**Decision:**
- Add the `tiler` effect to `nakkash-format` (`scale`, `center`, `blend`).
- Implement `distort::tiler` in `nakkash-raster`, remapping each pixel `(p - center) / scale +
  center` wrapped modulo the layer bounds `[x0, x1) × [y0, y1)` and blending with the pre-effect
  pixels by `blend`.
- Map `CC Tiler` (`-0001` as unit `scale`, `-0002` as `center` defaulting to `SourceCentre`,
  `-0003` as `blend`) in `nakkash-import`.

**Consequences:** Clears all 3 `CC Tiler` gaps in the corpus (`m545`, `m735`, `m736`).
