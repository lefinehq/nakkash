### D266. Add vector `wiggle-paths` shape modifier displacing subdivided vertices over time

**Context:** Shape layers using the wiggle paths operator (`ADBE Vector Filter - Roughen`,
accounting for 5 unsupported items in `m608`) subdivide segments and displace vertices smoothly over
time with configurable correlation and corner or smooth interpolation.

**Decision:**
- Add the `wiggle-paths` modifier item kind to `nakkash-format`'s `SHAPES` registry (`size`,
  `detail`, `wiggles`, `correlation`, `temporal-phase`, `spatial-phase`, `seed`; setting `points`:
  `corner` | `smooth`).
- Pass the layer's local time (`local.frame / fps`) through `shape::Reach` and implement
  `wiggle_paths::apply` in `nakkash-scene` using smooth interpolated 1D noise per vertex blended
  with a correlated subpath offset, joined as corner lines or Catmull-Rom cubics.
- Map `ADBE Vector Filter - Roughen` in `nakkash-import`.

**Consequences:** Clears all 5 `ADBE Vector Filter - Roughen` gaps in `m608`.
