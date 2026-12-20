### D259. Add `matte-choker` effect for iterative alpha softening and choking

**Context:** Projects using matte choking (`ADBE Matte Choker`) refine alpha edges by alternating
Gaussian softening with configurable choke thresholds and grey-level softness across two passes and
one or more iterations. It accounts for 7 unsupported effect instances across `m608`, `m774`, and
`m829`.

**Decision:**
- Add the `matte-choker` effect to `nakkash-format` (`softness-1`, `choke-1`, `gray-softness-1`,
  `softness-2`, `choke-2`, `gray-softness-2`, `iterations`).
- Implement `blur::matte_choker` in `nakkash-raster`, running two Gaussian alpha-blur and
  threshold-contrast passes per iteration while preserving straight interior colour and filling
  expanded edges from the blurred halo.
- Map `ADBE Matte Choker` (`-0001..=-0007`) in `nakkash-import`.

**Consequences:** Clears all 7 `ADBE Matte Choker` gaps across `m608`, `m774`, and `m829`.
