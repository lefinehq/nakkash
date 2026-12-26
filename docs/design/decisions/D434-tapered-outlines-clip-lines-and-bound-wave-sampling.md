### D434. Tapered outlines clip straight lines and bound wave sampling

**Status:** accepted, 2026-12-26.

**Context.** D194 ([D194](D194-a-tapered-outline-samples-only-what-its-view-can-show.md)) bounded how finely `taper::outline_in` flattens curved segments inside a `View`, leaving straight lines, closing edges, and wave-knot allocation unbounded. The scene fuzzer's `capacity overflow` finding (`f6ea3357a8fd`) is a screen-space waved gradient stroke on a star under a repeater with `offset: 32` and `scale: [-29, 0]`, magnifying the path by roughly `6.25e46` px. The same root causes also triggered panics and multi-second timeouts on sibling layer-space and screen-space inputs:

1. `Pen::knots(length)` eagerly built a `Vec<f64>` of `(length / step).ceil() as usize` wave knots across the entire path length, including hidden stretches; a huge visible or hidden length saturated the cast to `usize::MAX` and panicked with `capacity overflow` (also reproduced by `rect [1e20, 10]` and `ellipse [1e20, 10]` with `wave-amount: 1`).
2. `Cull::piece_of` ignored `Seen::Split` for `PathSeg::Line`, and `lines()` passed `PathEl::ClosePath` straight to `Line::close()` without calling `Cull`, leaving `10^46`-px edges wholly visible.
3. `Cull::piece` compared the reach-inflated bounding box against `self.side` instead of the raw transformed control hull, spending `MOST_SPLITS` whenever stroke reach exceeded the window.
4. `Pen::refine` refined against raw `self.tolerance` without D194's `FINEST_SHARE` floor or a per-outline cap, allowing extreme waved strokes (`ellipse [27, 0]` under `repeater 82 scale [2, 11]`, tiny `wavelength`, or huge `wave-units: cycles` under `1e46` scale) to time out.
5. `taper::stretch` could overflow `sum * sum - 4.0 * det * det` to `NaN` for scales above `1e77`, and `screen::affine` / `screen::projected` / `taper::outline_in` lacked non-finite guards on transformed coordinates and transforms.

**Decision.**

- Keep `taper::outline_in` bounded across lines, curves, closing edges, waves, and extreme scales in `crates/nakkash-raster/src/taper.rs`:
  - Add `MOST_WAVE_KNOTS = 32_768` and `MOST_REFINES = 65_536` per outline.
  - Scale `stretch(transform)` by its largest entry magnitude when outside `1e-70..=1e70` (leaving normal transforms bit-identical) and return `f64::INFINITY` on non-finite coefficients.
  - Guard `outline_in` against non-finite `half`, `tolerance`, `view.transform`, or `NaN` window bounds.
  - Split `Line`, `Quad`, and `Cubic` segments with overflow-safe de Casteljau midpoints (`0.5 * a + 0.5 * b`), include `PathSeg::Line` in `Seen::Split`, pass `ClosePath` closing edges through `Cull`, and compare the uninflated transformed hull `raw` against `self.side` in `Cull::piece` while avoiding `Inf - Inf` when inflating finite edges.
  - Replace the eager `Pen::knots` vector with per-stretch `f64` wave-knot stepping bounded by `total_visible / MOST_WAVE_KNOTS`, guarded by `next_idx > idx` (never casting `from / step` or `length / step` to `usize`).
  - Handle astronomical prefixes where `from + stretch.length == from` as a single constant-radius trapezoid, keep stack-allocated ramp knots (at most 2), skip hidden/degenerate stretches in joins and caps, and guard `join`/`cap`/`dot`/`arc` against non-finite radii or angles.
  - Bound `Pen::refine` by `width_tolerance = self.tolerance.max(self.half * FINEST_SHARE)` and `MOST_REFINES`.
- Guard `screen::affine` against non-finite `leaf` transforms or transformed paths (`path_is_finite`), and `screen::projected` against non-finite `to_frame` homographies, in `crates/nakkash-raster/src/screen.rs`.

**Why.** A stroke drawn on a finite viewport can only show the stretches intersecting that viewport, so clipping straight lines and closing edges alongside curves keeps geometry proportional to the window and halvings logarithmic in magnification. Stepping wave knots in `f64` solely inside visible stretches avoids allocating for hidden or unresolvable wave counts while keeping all normal tapered and waved strokes bit-identical (zero ULP change inside `1e-70..=1e70`). Capping wave knots and refinements protects the remaining unbounded cases (`View::EVERYTHING` or exhausted `MOST_SPLITS`).

**What is verified and what is derived.** Verified by the staged fuzz regression case `crates/nakkash-fuzz/tests/cases/crash-f6ea3357a8fd/` (flipped from `open` after confirming in-process reproduction, to `fixed`), unit tests in `crates/nakkash-raster/tests/unit/taper.rs` and `crates/nakkash-raster/tests/unit/screen.rs`, zero snapshot diffs in `nakkash-engine --test compat` (`tapers`, `width-space`), and CLI probe measurements recorded in the sprint log. Derived: output once `MOST_WAVE_KNOTS` or `MOST_REFINES` binds degrades smoothly to coarser width sampling only on frames spanning tens of thousands of unresolved waves or extreme magnifications.

**Consequences.** Extreme straight lines, closed outlines, curves, and screen-space or layer-space waved strokes under huge repeaters no longer panic with `capacity overflow`, hang in refinement, or produce `NaN` singular values. Normal scenes keep the exact same outlines and pixels.

**Not covered.** As noted in D194, dashed tapered strokes are still cut into dashes before `Cull` (D188 handles dash periods under 1 px), and projected screen-space strokes (`screen::seen`) still flatten curves before clipping to the window.
