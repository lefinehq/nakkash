### D261. Add `bender` effect bending a layer laterally along a spine

**Context:** Projects using spine-based lateral bending (`CC Bender`, accounting for 8 unsupported
effect instances across `m750` and `m751`) displace pixels perpendicular to a spine from `base` to
`top` using one of four curves (`bend`, `marilyn`, `sharp`, `boxer`).

**Decision:**
- Add the `bender` effect to `nakkash-format` (`amount`, `top`, `base`; settings `curve`: `bend` |
  `marilyn` | `sharp` | `boxer`, `proportional`: `on` | `off`).
- Implement `distort::bender` in `nakkash-raster`, projecting each pixel onto the `base`→`top`
  spine frame and shifting perpendicularly by `curve(t) * amount / 100`, optionally scaled by the
  spine length when `proportional` is `on`.
- Map `CC Bender` (`-0001..=-0005`) in `nakkash-import`.

**Consequences:** Clears all 8 `CC Bender` gaps across `m750` and `m751`.
