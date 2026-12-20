### D269. Add `glass` effect refracting and shading through a bump height map

**Context:** Projects using height-map glass refraction (`CC Glass`, clearing the final 2 gaps on
`m608` and 1 gap on `m548`) smooth a chosen image channel into a height field, derive surface
normals, refract the image along those normals, and shade the surface with Blinn-Phong lighting.

**Decision:**
- Add the `glass` effect to `nakkash-format` (`height`, `softness`, `displacement`,
  `light-intensity`, `light-color`, `light-height`, `light-direction`, `ambient`, `diffuse`,
  `specular`, `roughness`, `metal`; setting `property`: `alpha` | `red` | `green` | `blue` |
  `luminance` | `lightness`).
- Implement `blur::glass` in `nakkash-raster`, Gaussian-smoothing the selected height channel,
  computing central-difference normals scaled by `height`, sampling refracted coordinates by
  `displacement`, and applying directional Blinn-Phong lighting.
- Map `CC Glass` (`-0001..=-0023`) in `nakkash-import`.

**Consequences:** Clears all 3 `CC Glass` gaps across `m548` and `m608`, bringing `m608` to zero
unsupported items.
