### D262. Add `hex-tile` effect tiling and folding across a hexagonal lattice

**Context:** Projects using hexagonal tiling (`CS HexTile`, the sole remaining gap on `m631`)
partition the layer into a rotated hexagonal lattice about a centre point and repeat or mirror the
source image across neighbouring hexagons.

**Decision:**
- Add the `hex-tile` effect to `nakkash-format` (`radius`, `center`, `rotation`, `smearing`;
  settings `render`: `tile` | `fold-aligned` | `fold-seamlessly`, `lock-center`: `off` | `on`).
- Implement `distort::hex_tile` in `nakkash-raster`, converting rotated pixel coordinates to
  axial/cube hex coordinates via cube rounding and folding or tiling back into the centre hexagon.
- Map `CS HexTile` (`-0001..=-0006`) in `nakkash-import`.

**Consequences:** Clears `CS HexTile` and brings `m631` to zero unsupported items.
