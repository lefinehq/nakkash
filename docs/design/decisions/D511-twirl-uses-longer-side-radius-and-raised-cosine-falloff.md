### D511. Twirl uses longer-side radius and raised-cosine falloff

**Status:** accepted, 2026-12-28.

**Context.** [D248](D248-twirl-rotates-pixels-around-a-centre-with-radial-falloff.md) added `twirl` with three unmeasured assumptions: `max_r = (radius / 100) · 0.5 · hypot(width, height)` (half-diagonal), `space.bounds` as already grown by earlier effects, and quadratic falloff `(1 - dist / max_r)^2`. On `m566` `f0009` (`text-3/distortion-3`, `1920 × 1080`, `radius = 50%`, `center = [960, 540]`, `transform` scale `~1.12` before `twirl`), those choices collapsed the twist prematurely, turning the nearly straight tilted bar into a tight S-curve and leaving `content_error` at `0.20154`.

**Decision.**
1. Compute `max_r = (radius / 100) · max(width, height)` (returning early if non-finite or `<= 0`) as a circular radius from the longer side of the layer's box.
2. In `Painter::space`, pass the layer's own un-grown `layer.bounds` to `twirl` so earlier effects such as `transform` or blurs do not inflate its radius. Layers without a box of their own still fall back to `space.frame` ([D209](D209-a-layer-without-a-box-meets-the-canvas-it-sits-on.md)), then the grid.
3. Replace quadratic falloff `(1 - u)^2` with circular raised-cosine falloff `0.5 · (1 + cos(π · u))` where `u = dist / max_r` for `dist < max_r`, leaving `dist >= max_r` unchanged.
4. Update the `twirl` `radius` parameter doc string in `nakkash-format` and `nakkash-raster` to state "percentage of the layer's longer side".

**Why.** A direct 2D subpixel fit over 442 top/bottom edge points on `m566` `f0009` separates the radius rule, box choice, and falloff shape:

| Model | Free `R` (px) | Fixed `R = 960` RMSE (px) | Grown `R = 1073` RMSE (px) | Full-frame `cmae` (`f0009`) |
| --- | --- | --- | --- | --- |
| Quadratic `(1 - u)^2` | 1461.0 | 3.163 | 2.142 | 0.2015 (before) |
| Linear `1 - u` | 879.6 | 0.686 | 1.122 | 0.0651 |
| Raised-cosine `0.5·(1 + cos(πu))` | 963.5 | 0.274 | 0.875 | 0.0310 (`7.74°`) / 0.0280 (`7.90°`) |

An elliptical metric (`rx = 960, ry = 540`) is worse (`0.419 px` RMSE free `A`, `0.709 px` at `7.90°`) than the circular longer-side radius (`0.274 px` / `0.280 px`). Smoothstep (`1 - 3u^2 + 2u^3`) fits `f0009` nearly identically (`0.268 px` free `A`, `0.332 px` at `7.90°`), while raised-cosine gives slightly lower residual at the evaluated `7.90°` angle (`0.280 px` vs `0.332 px`) and lower full-frame `cmae` (`0.03102` vs `0.03389` at `4.004 s`; `0.02797` vs `0.02856` at `4.000 s`). Both `m566` `f0009` and `f0010` improve substantially with zero changes to pixels outside `max_r`.

**What is verified and what is derived.** Verified: unit tests in `nakkash-raster` for wide (`100 × 40`) and tall (`40 × 100`) longer-side radii, exact raised-cosine angles at `u = 0.25` and `u = 0.5`, opposite sign symmetry, non-positive radius no-op, and `twirl` following a `2×` `transform` effect using `layer.bounds`; snapshot updates for `reference__the_scene_catalogue.snap` (doc string only) and `compat__v1__twirl.snap` (frames 4 and 9 only); single-frame renders with the rebuilt binary (`m566` `f0009` `0.20154 -> 0.03090`, `full_mae` `0.01142 -> 0.00157`; `f0010` `0.02701 -> 0.02192`, `full_mae` `0.00107 -> 0.00087`; `m573` `f0008` `0.008304 -> 0.008365`, `f0012` `0.008938 -> 0.008771`, `f0016` `0.009321 -> 0.009181`). Derived: `smoothstep` and raised-cosine are within `~0.05 px` on `m566` `f0009` because the bar only spans `r <= 450 px` (`u <= 0.47`); a future corpus sample with stronger twist near `u = 0.6..0.9` could distinguish them further.

**Consequences.** Any scene using `twirl` now twists with the reference renderer's longer-side radius and smooth `C^1` raised-cosine taper without box inflation from preceding effects. The scene schema and defaults are unchanged.
