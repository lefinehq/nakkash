### D268. Add `image-wipe` effect wiping a layer by a blurred channel gradient map

**Context:** Projects using image-based gradient wipes (`CC Image Wipe`, used in `m563`) erase
pixels progressively according to a selectable channel of a blurred gradient map, with optional
edge softness and auto-softness tapering near completion extremes.

**Decision:**
- Add the `image-wipe` effect to `nakkash-format` (`completion`, `softness`, `blur`; settings
  `auto-softness`: `off` | `on`, `property`: `luminance` | `red` | `green` | `blue` | `alpha` |
  `lightness` | `hue` | `saturation`, `polarity`: `normal` | `inverted`).
- Implement `blur::image_wipe` in `nakkash-raster`, optionally Gaussian-blurring the layer snapshot
  before extracting the chosen channel and multiplying pixel premultiplied RGBA by the smooth wipe
  mask.
- Map `CC Image Wipe` (`-0001..=-0009`) in `nakkash-import`.

**Consequences:** Clears `CC Image Wipe` in `m563`.
