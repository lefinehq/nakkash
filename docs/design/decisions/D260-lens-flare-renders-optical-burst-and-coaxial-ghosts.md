### D260. Add `lens-flare` effect rendering optical flare burst and coaxial ghosts

**Context:** Projects using synthetic lens flares (`ADBE Lens Flare`) render a bright optical
core, radial diffraction spikes, halo ring, and coaxial ghost discs along the axis through the
flare centre and layer centre, screened over the layer and blended back with the original. It
accounts for 4 unsupported effect instances across `m563`, `m774`, and `m775`.

**Decision:**
- Add the `lens-flare` effect to `nakkash-format` (`brightness`, `center`, `blend`; setting
  `optic`: `zoom-50-300` | `prime-35` | `prime-105`).
- Implement `generate::lens_flare` in `nakkash-raster`, synthesizing the core corona, lens-profiled
  diffraction rays, chromatic halo ring, and coaxial ghost discs, composited via screen blend over
  the layer's straight RGB and scaled by `brightness * (1 - blend)`.
- Map `ADBE Lens Flare` (`-0001..=-0004`) in `nakkash-import`.

**Consequences:** Clears all 4 `ADBE Lens Flare` gaps across `m563`, `m774`, and `m775`.
