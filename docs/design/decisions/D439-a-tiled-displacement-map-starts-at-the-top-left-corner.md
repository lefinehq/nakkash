### D439. A tiled displacement map starts at the top-left corner

**Status:** accepted, 2026-12-27.

**Context.** In `displacement-map`, `behaviour: "tile"` (`Lay::Tile` in `crates/nakkash-raster/src/distort.rs`) previously aligned the map's centre to the target box's centre before wrapping with `rem_euclid`. When the target and map sizes are not odd-multiple matches (such as a `1920x1080` map tiled over a `3840x2160` or `2160x3840` composition), every tile seam shifted by half the difference between the target and map dimensions.

The two scored corpus templates that use `behaviour: "tile"` (`m574` at `3840x2160` and `m779` at `2160x3840`, both reading the `1920x1080` `glitch-map-h-1` composition whose solids end at `x = 1908` and `y = 920` when its taller layer is inactive) expose the offset directly in their reference frames:
- On `m574` `f0002`, the reference places the vertical map seam at `x = 1907/1908` (shifted to `1939` by `stereo-3d`), whereas centred tiling put it at `x = 960` and `x = 2867`.
- On `m779` `f0002`, the reference places the vertical seam at `x = 1907/1908`, whereas centred tiling put it at `x = 2028`.
- On `m779` `f0012`, the reference places the `y = 920` map edge at `y = 2000` (`1080 + 920`), and `f0002`/`f0003`/`f0011` place the `y = 1080` edge at `y = 2160` (`1080 + 1080`), whereas centred tiling placed them at `y = 2300` and `y = 2460`.

The third corpus template with `behaviour: "tile"` (`m614`, excluded) pairs a `1920x1080` target with a `1920x1080` map, where top-left and centred tiling coincide.

**Decision.** Anchor `Lay::Tile` at `target.origin()` on both CPU and GPU:
- In `crates/nakkash-raster/src/distort.rs` (`Lay::point`), map `[x, y]` to `[map.x0 + (x - target.x0).rem_euclid(map.width()), map.y0 + (y - target.y0).rem_euclid(map.height())]` whenever `map.width() > 0.0 && map.height() > 0.0`. On adjusting layers, `target` is already the composition canvas seen from the layer ([D424](D424-a-map-lies-on-the-canvas-an-adjusting-layer-adjusts.md)), so tiling starts at the canvas's top-left corner while `edges: "wrap"` still wraps round the layer's own box.
- In `crates/nakkash-gpu/src/effects/distort.rs` (`displacement_map`), set `p.v[4]` to `k = target.origin().to_vec2()` and `j = map.origin() - target.origin()`, matching CPU exactly without changing any shader arithmetic in `crates/nakkash-gpu/src/shaders/distort.wgsl`. Update the `v4` comment in `distort.wgsl`.
- Empty maps (`width <= 0 || height <= 0`) keep their centred fallback, matching `Lay::reach`.

**Why.** Tiling from the target box's (or canvas's) top-left corner matches the reference seam positions on both landscape (`m574`) and vertical (`m779`) compositions with a single formula and no special cases. Simulating the top-left origin lowered error on all six active frames checked across `m574` and `m779`.

**What is verified.** Unit tests in `crates/nakkash-raster/tests/unit/distort.rs` verify top-left alignment on an even-multiple `4x2` / `2x1` map (including non-zero `map.origin()`) and on an adjusting canvas with an offset origin while wrapping round the layer's own box. GPU parity test `a_tiled_displacement_map_aligns_top_left_on_even_multiple_sizes` verifies CPU/GPU agreement on `180x120` / `90x60` targets both directly and over a shifted canvas.

**Consequences.** Any scene using `displacement-map` with `behaviour: "tile"` where the map size differs from the target (or canvas) size now aligns its tile grid to the target's top-left corner rather than its centre.

**Not settled.** On `m779`, the reference frames still show unexplained clear-displacement bands outside `y = 1780..2160` (`f0002`/`f0011`), `y >= 2000` (`f0012`), and below the rotated cut line matching `y = 2160` (`f0003`). Those bands are left open and are not special-cased here.
