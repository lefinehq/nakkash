### D267. Add `color-threshold` effect binarizing luminance, RGB, saturation, or alpha

**Context:** Projects using per-channel thresholding (`CC Threshold`, accounting for 2 unsupported
instances in `m751`) binarize luminance, per-channel RGB, HSV saturation, or alpha against a
cutoff level, optionally inverted and blended back with the original.

**Decision:**
- Add the `color-threshold` effect to `nakkash-format` (`level`, `blend`; settings `channel`:
  `luminance` | `rgb` | `saturation` | `alpha`, `polarity`: `normal` | `inverted`).
- Implement `colour::color_threshold` in `nakkash-raster`, thresholding alpha directly on
  premultiplied alpha (preserving straight colour) and luminance/RGB/saturation on straight RGB.
- Map `CC Threshold` (`-0001..=-0004`) in `nakkash-import`.

**Consequences:** Clears all `CC Threshold` gaps in the corpus (`m751`).
