### D270. Add `card-wipe` effect flipping a grid of cards away in sequence

**Context:** Projects using card-grid transitions (`APC CardWipeCam`, accounting for 18 unsupported
instances across `m563`, `m609`, `m616`, and `m816`) split a layer into a `rows × columns` grid of
cards that flip away sequentially along an axis with configurable transition width, flip order, and
timing randomness.

**Decision:**
- Add the `card-wipe` effect to `nakkash-format` (`completion`, `width`, `rows`, `columns`,
  `card-scale`, `randomness`, `seed`; settings `flip-axis`: `x` | `y` | `random`, `flip-direction`:
  `positive` | `negative` | `random`, `order`: 9 directional/diagonal/gradient orders).
- Implement `distort::card_wipe` in `nakkash-raster`, computing per-card trigger progress from the
  flip order and seeded randomness, foreshortening each turning card by `cos(π · progress)` along
  its flip axis, and hiding cards flipped past 90°.
- Map `APC CardWipeCam` in `nakkash-import`.

**Consequences:** Clears all 18 `APC CardWipeCam` gaps across `m563`, `m609`, `m616`, and `m816`,
bringing both `m609` and `m616` to zero unsupported items.
