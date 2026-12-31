### D516. Widened adjusting layers isolate canvas-dependent filters on the frame window

**Status:** accepted, 2026-12-29.

**Context.** Under [D515](D515-adjusting-layer-widens-below-for-off-frame-reads.md), when a flat adjusting layer widens its input grid past the frame to read off-frame pixels from layers below, any earlier adjusting layer inside `below` ran directly on the widened grid instead of the composition frame.

In `m774` (`scene-1` and `scene-2`), `glow-2` (`glow` 16, `glow` 160) widened `below` to `2332×1492` (`shift = (206, 206)`). An earlier bounded adjusting layer (`text-effects`) ran `radial-blur` with `edges: repeat` and `composite-original` (`screen`) directly on that `2332×1492` grid, so `edges: repeat` clamped at the widened transparent margin rather than the `1920×1080` frame border and blurred ~200 px of transparency inward. Over the white root background, this raised `m774`'s 20-frame error from `0.0361` to `0.0715`. In addition, `projected::nodes_extent` treated bounded adjusting layers with `Reach::Anywhere` effects as `Extent::Everywhere`, inflating the outer widened grid on all four sides even when only one edge extended past the frame.

At the same time, after `radial-blur` animates to zero in `m774` (`f0008`, `f0010`), `glow-2`'s widening genuinely improves the bottom edge (where a shifted flare extends 56 px past `y = 1080`), moving bottom-5-row mean brightness from `0.0454` (unwidened) to `0.0718` (widened) against reference `0.0781`.

**Decision.**
- Add `Effect::is_pointwise_grid_invariant(has_layer_box)` in `crates/nakkash-raster/src/effect.rs`. It accepts only zero-reach effects that are independent of neighbouring pixels, the working grid's origin and dimensions, the pre-effect original, echo/time-displace history, pins, movements, and external inputs. Box-fallback effects (`venetian-blinds`, `linear-wipe`, `vignette`, `spotlight`) qualify only when the layer has a fixed box (`bounds` or `frame`); `light-sweep` qualifies only when edge highlighting is inactive; `cartoon` (`Edges::Repeat` pre-blur plus Sobel) and `grain` (grid-indexed noise) return `false`.
- In `crates/nakkash-raster/src/projected.rs`, bound `nodes_extent` for adjusting layers with non-empty children by intersecting `after_effects(...)` with the adjusting layer's placed child extent (and leave `drawn` unchanged when opacity is zero or effects are empty).
- In `crates/nakkash-raster/src/render.rs`:
  - Track `frame_window: Option<[u16; 4]>` on `Painter`, recording the true composition frame `[left, top, width, height]` inside widened adjusting-layer buffers and propagating it across `alone()` / `alone_in_floats()` while keeping map-input and fixed-size float painters unwindowed.
  - Check `Painter::whole_box` against `self.frame_rect()` rather than the widened grid bounds so layers extending past the composition frame remain isolated on their own buffer.
  - Add `filter_widening_safe(filter)`: when a painter holds a `frame_window` and an inner adjusting layer is not widening-safe, crop `drawn_wide` to `frame_window` via `crop_surface_ref`, execute the filter on that exact unshifted frame-window painter, and write the patched frame window back via `replace_subrect` (in-place row copy on CPU; `project` plus masked `mix` on GPU).
  - Use `is_pointwise_grid_invariant` and the filter's active clipped region extent inside `Painter::filter_widened_grid`.

**Why.** Isolating canvas-dependent earlier adjusting layers onto the true composition frame keeps `edges: repeat` blurs, `cartoon`, `grain`, and `composite-original` identical to an unwidened render, while preserving D515's off-frame reads for pointwise-stacked adjusting layers (`m839`) and off-frame emitters (`m774`'s flare under `glow-2`).

**What is verified.**
- Unit tests in `crates/nakkash-raster/tests/unit/render.rs` cover `radial-blur` (`edges: repeat`) + `composite-original` under `glow` over white background, repeat-edge `gaussian-blur` under `displacement-map`, `cartoon` and `grain` isolation, and bounded `Reach::Anywhere` extent clamping.
- GPU parity test in `crates/nakkash-gpu/tests/parity/pins.rs` covers both GPU-accelerated (`gaussian-blur` under `glow`) and CPU-fallback (`radial-blur` + `composite-original` under `displacement-map`) isolated adjusting stacks.

**Consequences.** Stacked adjusting layers containing edge-clamping, neighbour-reading, grid-indexed, or original-reading effects no longer pull widened transparent margins into the composition frame, while pointwise adjusting stacks and outer spilling/distortion layers continue to read real off-frame content.
