### D301. Finished layers draw their body without cloning nodes

**Status:** accepted, 2026-12-20.

**Context.** `Identities` memoizes node identities for one frame by raw pointer address (`std::ptr::from_ref(node) as usize`), relying on the invariant that every `Node` hashed during a frame is borrowed from the frame's live node tree and never freed before the frame ends ([D90](D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md)).

`Painter::finished` ([D99](D099-layer-finishes-draw-where-the-layer-lands.md), [D171](D171-layer-finish-shadows-render-where-the-layer-lands.md)) cloned the `Layer` to clear `opacity`, `blend`, and `finishes` before drawing its body into the landing float buffer, then dropped that clone. When a finished layer held children that drew through `Reads::drawn` and the enclosing layer was reused within the same frame (for example as a matte source), the cloned children inserted temporary heap addresses into `Reads.ids`. Once `body` dropped, later allocations reused those addresses for unrelated nodes, causing `Identities::node` to return stale identities and `Reads::drawn` to hand back the wrong cached pixels.

The fuzz loop surfaced this nondeterminism across five scene relation cases (`5f3fd013c47f` `roundtrip`, `2e4d4f4ee52e` `edit-inverse`, `97762bfa52b7` `edit-inverse`, `fce53654169e` `remap-identity`, and `2c8dd010c4ed` `split`), all of which immediately failed with `NAKKASH_VERIFY_HITS=1` reporting cached identity mismatches.

**Decision.** Stop cloning `Layer` in `Painter::finished`:

- Add `Layer::is_body_isolated` in `nakkash-raster` (`list.rs`) covering isolation without `opacity`, `blend`, or `finishes`, and express `Layer::is_isolated` in terms of it.
- Split `makes_body_pixels` from `makes_pixels` and add `Painter::layer_body(layer, parent, as_body)` in `render.rs`, threading effective `blend` and `as_body` into `widened_grid`, `widened`, `floated`, `projected`, `solid`, `lay_drawn`, `on_plane`, and `on_plane_in`.
- Update `Painter::finished` to pass `layer` directly to `finish_grid` and `sub.layer_body(layer, body_parent, true)` so every hashed node stays borrowed from the live frame tree.
- Match `Painter::finished` drawing the body in floats at either quality inside `draws_children_alone` and `Reads::count` (`floats || layer.shutter || !layer.finishes.is_empty()`).

**Why.** Preserving borrowed references keeps the `Identities` pointer memoization invariant intact with zero extra allocations and makes finished layers deterministic across repeated renders, mattes, thread counts, and frame splits.

**Verified.** Added raster unit tests `finished_layer_with_pixel_children_keeps_stable_identities_across_reuse` and `finished_layer_children_are_counted_as_floated_at_fast_quality`, and added all five fuzz repros under `crates/nakkash-fuzz/tests/cases/` with status `fixed`.
