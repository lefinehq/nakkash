### D263. Add `stereo-3d` effect combining shifted left and right stereoscopic views

**Context:** Projects using stereoscopic/anaglyph compositing (`ADBE 3D Glasses2`, accounting for 5
unsupported effect instances across `m574`, `m614`, and `m779`) combine horizontally and vertically
offset left and right views into anaglyph (including balanced coloured red/blue RGB split),
difference, interlaced, side-by-side, or over-under outputs.

**Decision:**
- Add the `stereo-3d` effect to `nakkash-format` (`convergence`, `vertical`, `balance`; settings
  `view`: `stereo-pair` | `over-under` | `interlace` | `difference` | `red-green` | `red-blue` |
  `balanced-red-green` | `balanced-red-blue` | `balanced-colored-red-blue`, `swap`: `off` | `on`).
- Implement `distort::stereo_3d` in `nakkash-raster`, sampling offset left and right views in layer
  space and combining them according to `view` and `balance`.
- Map `ADBE 3D Glasses2` (`-0001..=-0008`) in `nakkash-import`.

**Consequences:** Clears all 5 `ADBE 3D Glasses2` gaps across `m574`, `m614`, and `m779`.
