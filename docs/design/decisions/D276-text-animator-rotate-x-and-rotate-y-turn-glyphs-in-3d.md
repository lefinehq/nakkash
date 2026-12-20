### D276. Text animator `rotate-x` and `rotate-y` turn glyphs in 3D

**Context.** Projects using per-character 3D text animators (`ADBE Text Rotation X` and
`ADBE Text Rotation Y`, 18 unsupported gaps across `m615`, `m826`, and `m847`) pitch and yaw
each selected glyph about its own anchor in 3D space.

**Decision.**
- Add `rotate-x` and `rotate-y` (degrees, default `0`) to the `ANIMATOR` registry in
  `nakkash-format` (`ANIMATOR_ROTATE_X`, `ANIMATOR_ROTATE_Y`).
- Accumulate `rotate_x` and `rotate_y` per glyph in `nakkash-scene`'s `animate`, and record each
  glyph's post-2D anchor `pivot` on `GlyphState`.
- Add `View::in_glyph_3d` (exact first-order Jacobian of the per-glyph 3D homography
  `Rx(rotate_x) * Ry(rotate_y)` about `pivot` at `depth`, reducing bit-identically to
  `View::in_depth` when both angles are `0`) and `View::flat_glyph_3d` (orthographic 2D
  projection for flat text layers) in `nakkash-scene::space`, called by `nakkash-engine`'s
  `render::text::draws`.
- Map `ADBE Text Rotation X` → `rotate-x` and `ADBE Text Rotation Y` → `rotate-y` in
  `nakkash-import`.

**Consequences.** Clears all 18 `ADBE Text Rotation X/Y` unsupported gaps (`m615`, `m826`, and
bringing `m847` to zero unsupported items).
