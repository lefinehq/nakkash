### D272. Add `sphere-map` effect projecting a layer onto a lit 3D sphere

**Context:** Projects using spherical projection (`CC Sphere`, the sole remaining gap on `m548`)
wrap a layer equirectangularly onto a rotatable 3D sphere of radius `radius` centred at `offset`
with Blinn-Phong lighting and hemisphere render modes.

**Decision:**
- Add the `sphere-map` effect to `nakkash-format` (`radius`, `offset`, `rotation-x`, `rotation-y`,
  `rotation-z`, `light-intensity`, `light-color`, `light-height`, `light-direction`, `ambient`,
  `diffuse`, `specular`, `roughness`, `metal`; setting `render`: `full` | `outside` | `inside`).
- Implement `distort::sphere_map` in `nakkash-raster`, orthographically projecting pixels onto the
  sphere, inversely rotating normals into texture space for equirectangular sampling, and shading
  with directional Blinn-Phong lighting.
- Map `CC Sphere` (`-0001..=-0026`) in `nakkash-import`.

**Consequences:** Clears `CC Sphere` and brings `m548` to zero unsupported items.
