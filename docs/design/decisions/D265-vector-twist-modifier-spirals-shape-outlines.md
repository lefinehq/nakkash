### D265. Add vector `twist` shape modifier rotating outlines about a centre

**Context:** Shape layers using the vector twist operator (`ADBE Vector Filter - Twist`, the sole
remaining gap on `m607`) rotate path outlines around a centre point by an angle proportional to
distance from the centre.

**Decision:**
- Add the `twist` modifier item kind to `nakkash-format`'s `SHAPES` registry (`angle` in degrees
  per 100 px, `center` point).
- Implement `twist::apply` in `nakkash-scene`, subdividing path segments into smooth cubic
  sub-segments and rotating every point and control handle around `center` by
  `angle.to_radians() * distance / 100.0`.
- Map `ADBE Vector Filter - Twist` (`ADBE Vector Twist Angle`, `ADBE Vector Twist Center`) in
  `nakkash-import`.

**Consequences:** Clears `ADBE Vector Filter - Twist` and brings `m607` to zero unsupported items.
