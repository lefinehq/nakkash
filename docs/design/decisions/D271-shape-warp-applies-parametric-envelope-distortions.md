### D271. Add `shape-warp` effect for parametric envelope distortions

**Context:** Projects using parametric warp envelopes (`ADBE WRPMESH`, the sole remaining gap on
`m576`, `m578`, and `m820`, and also used in `m790`) deform a layer with 15 envelope styles
(`arc`, `arch`, `bulge`, `flag`, `wave`, `fish`, `rise`, `fisheye`, `inflate`, `squeeze`, `twist`,
etc.) along a horizontal or vertical axis with horizontal and vertical perspective distortion.

**Decision:**
- Add the `shape-warp` effect to `nakkash-format` (`bend`, `h-distort`, `v-distort`; settings
  `warp-style` across all 15 envelopes, `warp-axis`: `horizontal` | `vertical`).
- Implement `distort::shape_warp` in `nakkash-raster`, remapping normalized layer coordinates
  through perspective distortion and the chosen warp envelope.
- Map `ADBE WRPMESH` (`-0001..=-0005`) in `nakkash-import`.

**Consequences:** Clears all 4 `ADBE WRPMESH` gaps, bringing `m576`, `m578`, and `m820` to zero
unsupported items.
