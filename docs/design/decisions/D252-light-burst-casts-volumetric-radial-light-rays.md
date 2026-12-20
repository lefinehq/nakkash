### D252. Light burst casts volumetric radial light rays

Adds the `light-burst` effect (`intensity` primary `0..=30000` % resting at `100`, `center` in layer px, `ray-length` `-1000..=1000` resting at `50`, `color` resting at white, `burst: straight | fade | center` resting at `fade`, `halo: off | on` resting at `off`, and `colorize: off | on` resting at `off`).

Each pixel marches 32 bilinear samples along the ray from `center` through the pixel weighted by `burst`, scales by `intensity / 100` (with optional inner `halo` boost and `color` tint when `colorize` is `on`), and composites the volumetric rays additively over the source layer. At `intensity == 0` or `ray-length == 0`, the effect is a no-op.

The importer maps `CC Light Burst 2.5` (`-0001..=-0007`) to `light-burst`, clearing all 4 gaps across `m563` and `m774`.
