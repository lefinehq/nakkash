### D258. Add `cell-pattern` effect generating 2D cellular Voronoi noise

**Context:** Projects using cellular noise (`ADBE Cell Pattern`, the sole remaining gap on `m544`
and also used in `m546`) generate procedural 2D Voronoi/Worley patterns with animated evolution,
dispersion, contrast, inversion, and overflow modes.

**Decision:**
- Add the `cell-pattern` effect to `nakkash-format` (`evolution`, `contrast`, `disperse`, `size`,
  `offset`, `seed`; settings `pattern`: `bubbles` | `crystals` | `plates` | `static-plates` |
  `crystallize` | `separator` | `pillow` | `tubular`; `polarity`: `normal` | `inverted`;
  `overflow`: `clip` | `soft-clamp` | `wrap-back`).
- Implement `generate::cell_pattern` in `nakkash-raster` using deterministic 3×3 Voronoi nearest
  and second-nearest distances (`f1`, `f2`) and cell hashes, with continuous orbital evolution.
- Map `ADBE Cell Pattern` (`-0001..=-0018`) in `nakkash-import`.

**Consequences:** Clears all 4 `ADBE Cell Pattern` gaps (`m544`, `m546`), bringing `m544` to zero
unsupported items.
