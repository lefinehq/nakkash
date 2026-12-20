### D250. Median replaces each pixel with its neighbourhood median

Adds the `median` effect (`radius` primary `0..=500` px resting at `0`, and `alpha: off | on` resting at `off`).

When `radius > 0`, straight RGB channels (and alpha when `alpha` is `on`) are quantized to 8-bit levels and filtered with a constant-time per-pixel sliding column-histogram 2D median over the edge-clamped `(2·rx + 1) × (2·ry + 1)` neighbourhood, scaling `radius` by the layer transform's X/Y scale so large radii stay fast and deterministic. At `radius == 0`, the effect is a no-op.

The importer maps `ADBE Median` (`-0001`, `-0002`) to `median`, clearing all 90 `ADBE Median` unsupported gaps across `m593`, `m782`, and `m784`.
