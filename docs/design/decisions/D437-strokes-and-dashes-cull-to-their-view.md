### D437. Strokes and dashes cull to their view

**Status:** accepted, 2026-12-27.

**Context.** [D188](D188-a-dash-pattern-finer-than-a-pixel-is-drawn-as-the-share-it-covers.md) collapsed dash patterns shorter than `1` px into solid strokes, and [D194](D194-a-tapered-outline-samples-only-what-its-view-can-show.md) / [D434](D434-tapered-outlines-clip-lines-and-bound-wave-sampling.md) culled tapered strokes to the painter's view, leaving three gaps open:

1. Untapered strokes in `Painter::path`, `Painter::screen_stroke`, and shaped glyph outlines ([D326](D326-text-strokes-follow-the-shaped-outline.md)) passed whole paths directly into the rasteriser's stroke expander, even when nearly all of the outline lay far off-canvas (`limit-time-stroke-17`: a 100-point star with `inner-roundness: 1` under `repeater: 14, scale: [1, 7]`, reaching `~10^11` units tall, took `0.59 s` in `check --mem-mib 512`, `355.54 ms` in static `render`, and `7.97 s` moving with `mblur: true`).
2. Dashed strokes with periods at or above `1` px bypassed D188 and expanded dashes across the entire off-canvas perimeter (`limit-memory-dash-16` with `dash: 1.5`: `1254.74 ms` and `998.6 MiB` peak resident on a `2e6`-unit expanded ellipse).
3. Tapered dashed strokes inside `taper::outline_in` called `kurbo::dash` on the whole unculled path before `taper::Cull` ran (documented as "Not covered" in [D194](D194-a-tapered-outline-samples-only-what-its-view-can-show.md); `dash-16` with `dash: 1.5, taper-start-length: 0.5` took `993.81 ms` and `614.4 MiB`).

**Decision.**

- Expose `StrokeStyle::to_vello_undashed` and `pub(crate) fn Dashes::lengths` in `crates/nakkash-raster/src/style.rs`.
- Add reusable, overflow-safe, `NaN`-safe view-based stroke and dash culling in `crates/nakkash-raster/src/taper.rs`:
  - `SeenStroke::{Empty, Original, Culled { path, dashed }}` and `cull_stroke(path, style, view)` sharing `View`, `stretch`, `tolerance`, `split_segment`, and `FINEST_SHARE`, capped at `MOST_STROKE_SPLITS = 65_536` per path.
  - Fast path for normal paths (zero extra allocations, returning `Original` unchanged when wholly inside `view.window` or when solid and no larger than the viewport's longer side, and `Empty` when disjoint from the reach-inflated window or with non-positive/non-finite width or zero/non-finite dash period).
  - Exact `O(1)` Liang-Barsky clipping for finite straight segments and iterative de Casteljau subdivision for `Quad`/`Cubic` curves (and overflowed lines), tracking hidden arc lengths with `seg_arclen` at `dash_tol = tol.min(1e-6).min(period * 1e-4).max(1e-9)` (matching `kurbo::dash`'s `1e-6` accuracy) so kept dash runs receive exact `start_phase = (offset + along).rem_euclid(period)`.
  - By the convex hull property of Bezier curves, stop subdividing once a curve's control hull lies wholly inside the reach-inflated window (`contains_rect(inflated_window, raw)`), preventing useless exponential splitting on anisotropic scales where `reach_px` exceeds the viewport (such as `limit-time-stroke-17`'s `scale: [1, 7^13]`).
  - Never emit `ClosePath` on partially culled closed subpaths (avoiding spurious chords across the window). For non-dashed closed subpaths with `any_hidden`, splice the first kept run onto the last when both endpoints of `start` are kept so the seam keeps its join; for dashed closed subpaths, keep them separate so phases remain exact.
  - Fall back to flattening at `tol.max(size * FINEST_SHARE)` when curve splits are exhausted (never looping on an overflowed `Line`).
- Add `dash_in` inside `taper::outline_in`, calling the same culling core with `extra_reach_px = (max_dash * stretch(view.transform)).min(side)` so visible dashes up to viewport length remain whole and retain exact taper ramps and cycle waves.
- Add `Painter::stroke_path_in` in `crates/nakkash-raster/src/render.rs` and wire all three untapered `stroke_path` call sites (`Painter::path`, `Painter::screen_stroke`, and shaped glyph outlines in `Painter::glyphs`).

**Why.** Only stroke geometry within the stroke's maximum reach (`half_width * miter_limit.max(SQRT_2) * stretch + 1 px`) of the viewport can affect a pixel. Culling before dashing bounds dash generation to the visible arc length for both untapered and tapered strokes while keeping normal in-view paths completely untouched. Stopping subdivision once a segment's control hull lies inside the convex inflated window guarantees no wasted splits when anisotropic transforms inflate `reach_px` past viewport dimensions.

**What is verified and what is derived.**

- Release probes (macOS):
  - `limit-time-stroke-17`: `check --mem-mib 512` `0.59 s / 50.1 MiB -> 0.08 s / 33.5 MiB` (`0 MiB` blocks); static `render` `355.54 ms / 62.1 MiB -> 36.10 ms / 47.7 MiB` (byte-identical: `max=0` across `2,073,600` px); moving `mblur: true` `7.97 s / 85.0 MiB -> 0.64 s / 71.9 MiB`.
  - `limit-memory-dash-16` original (`dash-3: 0.6`): `check --mem-mib 512` `0.00 s / 22.0 MiB`, `render` `2.68 ms / 32.7 MiB`.
  - `dash-16` with `dash: 1.5` untapered: `1254.74 ms / 998.6 MiB -> 14.90 ms / 38.4 MiB` (byte-identical: `max=0` across `2,073,600` px).
  - `dash-16` with `dash: 1.5, taper-start-length: 0.5`: `993.81 ms / 614.4 MiB -> 11.61 ms / 41.4 MiB` (`8` px `> 2` levels out of `2,073,600` at the two curve split seams).
  - `dash-16` with `repeater: 4` (`~2e8` units) and `dash: 1.5`: `13.22 ms / 44.3 MiB`.
- Unit tests in `crates/nakkash-raster/tests/unit/taper.rs` cover in-view/off-view fast paths, lines/quads/cubics across transforms/caps/joins (verifying exact `0.01`-px stroke expansion equivalence for split Beziers), closed-subpath seam joins without spurious closing chords, positive/negative/over-period dash offsets on even/odd/dot patterns, zero-length dot phase positions, tapered dashed ramps across window edges, and extreme/non-finite inputs.
- Budget test `giant_off_canvas_strokes_and_dashes_stay_within_budget` in `crates/nakkash-raster/tests/budget.rs` covers all three extreme cases within `64 MiB` working memory.
- Fuzz cases `limit-time-stroke-17` and `limit-memory-dash-16` are marked `fixed` (leaving zero `open` cases in `crates/nakkash-fuzz/tests/cases/`).

Derived, not measured: on exact zero-length dashes (`[0.0, 12.0]`), `kurbo::stroke_undashed` skips segments where `p1 == p0` exactly, so culling avoids floating-point accumulation noise in dot coordinates (checked directly via `MoveTo` coordinates) without altering the upstream stroke expander's zero-length line behavior.

**Consequences.** Giant off-canvas untapered strokes, dashed strokes past the 1 px cutoff, and tapered dashed strokes stay bounded in time and memory proportional to what the viewport shows, closing D194's remaining dashed-taper gap and the last two open fuzz limit cases ([D103](D103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and.md)). Normal in-view strokes are byte-identical.
