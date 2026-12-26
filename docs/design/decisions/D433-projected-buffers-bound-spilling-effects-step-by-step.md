### D433. Projected buffers bound spilling effects step by step

**Status:** accepted, 2026-12-26.

**Context.** D187 ([D187](D187-a-widened-grid-holds-only-what-later-effects-read.md)) changed `Painter::widened_grid` to intersect each effect step's reach with what later effects read when the preceding effect spills (`Effect::spills`). That left the projected buffer planner (`projected::Plan::made`) still computing `seen_box.inflate(total_reach).intersect(final_extent)`, where `total_reach` sums every effect's reach and `final_extent` is already inflated by spilling effects at the end of the stack.

On the scene fuzzer's `stopped by its time limit` repro `70890c59239d` (explicitly left open by D187), layer `l0` stacks `sharpen: 4000`, `drop-shadow: 4000` (softness 0), and `directional-blur: 860`. At full resolution (`214 × 158`) `widened_grid` kept working grids at `62.0 MiB` (`0.09 s`). During `nakkash check`, the frame is drawn at quarter scale (`54 × 40`), triggering `projected::whole_scale` ([D76](D076-a-composition-is-drawn-at-the-size-it-lands-at.md)) and `Plan::at` with `Density::AtLeast(1.0)`. `Plan::made` inflated `seen_box` by the full reach and hit `MAX_SIDE = 8192`, allocating two `8192 × 8192` float grids per frame (`1024 MiB` each, `4096.0 MiB` working grids across concurrent check frames, `5122.2 MiB` peak resident on `l0`, `4.02 s` check time). The same defect affected all four layer call sites of `Plan`: `Painter::projected`, `Painter::solid`, `Painter::crossing`, and `Painter::pinned`.

Cutting a multi-pass transparent blur strictly to `seen_box` is unsound because earlier box passes write energy past `seen_box` that later passes read back in (exposed on `m798`, whose 3D layers run 3-pass transparent `box-blur: 541` on `1920 × 1080` frames: `all content_error 0.0093 → 0.0097` without the intermediate halo). Likewise, a shifted soft `drop-shadow` translates its source before blurring, so the shifted source can lie outside both the input extent and `seen_box` while still blurring back into `seen_box`.

**Decision.**

- Add `SpillPasses` (`Single`, `ShiftedBlur { offset, step, passes }`, `Whole`) and `Effect::spill_passes` in `crates/nakkash-raster/src/effect.rs` describing how each spilling effect propagates pixels through intermediate passes inside its single working buffer:
  - `directional-blur`, single-pass/zero-radius `box-blur`, and zero-softness blurs/`drop-shadow` are `Single`.
  - Multi-pass transparent `box-blur`, `gaussian-blur`, `channel-blur`, `glow`, and soft `drop-shadow` are `ShiftedBlur` (using `offset` for `drop-shadow`'s translation, `step = radius + 2.0`, and the pass count).
  - Multi-pass `matte-choker` (which interleaves blur and choke passes) and any unrecognized spilling effect are `Whole` and keep the full upstream reach.
- Add step-by-step region computation (`step_region`) in `crates/nakkash-raster/src/projected.rs`, mirroring `Painter::widened_grid` (D187) in layer coordinates:
  - When every effect from `start` on has a bounded local reach (`Reach::Within`) and does not move pixels, compute `needs[k]` backward from `seen_box` (inflating `needs[start]` by `mask_reach(&layer.masks)`).
  - For each step `k` in `start..=effects.len()`, compute `prev_held` (the extent retained at step `k - 1`). When `effects[k - 1]` spills as `ShiftedBlur { offset, step, passes }`, shift `prev_held` by `offset` (`src`), include `src ∩ (needs[k] ⊕ passes·step)` when `offset != 0`, and union the intermediate-pass rectangles `(src ⊕ (p + 1)·step) ∩ (needs[k] ⊕ (passes - 1 - p)·step)` for `p` in `0..passes - 1`.
  - Set `cut = k == start || matches!(spill, Some(SpillPasses::Single | SpillPasses::ShiftedBlur { .. }))`, take `need = if cut { needs[k] } else { needs[0] }`, intersect `need` with the layer's extent at step `k` (reusing `content_extent` so child extents are computed once), and union non-empty rectangles into `region`.
  - Fall back to the full bounded `extent` (or `seen_box` when unbounded) if an effect from `start` on moves pixels, reads globally, or overflows `f64`.
- Expose `Plan::for_layer` and `Plan::pinned_layer` (keeping `Plan::new`, `Plan::at`, and `Plan::at_least` for `Painter::filter` and existing tests; marking `Plan::pinned` `#[cfg(test)]` and removing unused `reach_of`).
- Wire all four layer call sites in `crates/nakkash-raster/src/render.rs` (`projected`, `solid`, `crossing`, and `pinned`) to the new layer-aware constructors.
- Leave D398/D399 scale selection, `full_box`, `anchor`, `on_canvas_grid`, and `BORDER` untouched.

**Why.** Any pixel outside `needs[k]` at step `k` cannot influence `seen_box` through later local effects, and any pixel outside `extent_of(layer, &effects[..k])` draws nothing at step `k`. Keeping the exact intermediate-pass rectangles for `ShiftedBlur` guarantees that multi-pass transparent blurs and shifted soft shadows produce the same pixels as an unbounded zero-padded buffer without changing CPU or GPU blur kernels, while single-pass spilling effects (`drop-shadow` with softness 0, `directional-blur`) and far-off shadows allocate no extra halo. Non-spilling effects such as edge-repeating blurs retain `needs[0]` so buffer edges do not shift. Unclipped finite boxes keep the exact same `Plan` dimensions, `local` transform, and `region`.

**What is verified and what is derived.**

- Unit tests in `crates/nakkash-raster/tests/unit/projected.rs`:
  - `a_shrunk_layer_with_far_shadow_and_blur_stays_compact_and_matches_flat`: `sharpen(4000) + drop-shadow(4000, softness 0) + directional-blur(860)` at `0.25×` drops from `>= 4000 × 4000` (`Plan::at`) to `< 1500 × 1500` (`Plan::for_layer`).
  - `a_3d_tilted_layer_with_far_shadow_stays_compact_sharp_and_translation_invariant`: tilted 3D plane with `drop-shadow(2000, softness 0)` drops below `1024 × 1024`, keeps buffer scale `>= 1.0`, and maintains `shifted_interior_worst == 0` under `(3, 2)` translation.
  - `an_off_canvas_shape_casting_a_shadow_on_a_projected_plane_is_kept`: off-canvas caster remains in `plan.region` and matches the flat render (`worst <= 1`).
  - `a_pinned_layer_with_far_shadow_before_tilt_stays_compact`: `drop-shadow(2000, softness 0)` before `swivel-tilt` drops from `>= 4000 × 4000` (`Plan::pinned`) to `region < 500 × 350`, buffer `< 2048 × 1200` (`PIN_OVERSAMPLE = 2.0`).
  - `an_edge_repeating_blur_and_an_unclipped_box_match_flat_plan`: edge-repeating blur equals `Plan::at` identically, and an unclipped finite box with a spilling shadow keeps identical `width`, `height`, `local`, and `region`.
  - `a_multipass_box_blur_keeps_its_intermediate_halo_and_matches_full_buffer`: `m798` pattern (`1920 × 1080`, 3-pass transparent `box-blur: 541` at `0.952×`) retains the `>= 541 px` intermediate halo, uses less than half the pixels of `Plan::at`, and matches the full un-cut buffer with `worst == 0` on a `120 × 80` edge-touching layer.
  - `a_shifted_soft_drop_shadow_keeps_its_off_canvas_blur_source`: `drop-shadow(direction 90, distance 120, softness 400)` keeps its shifted `[120..180]` source in `plan.region`.
- Budget tests in `crates/nakkash-raster/tests/budget.rs`: `projected_and_whole_scale_far_spilling_effects_stay_within_budget` passes for both quarter-scale `whole_scale` and 3D projected layers running `70890c59239d`'s `l0` stack (`peak_working < 64 MiB`).
- Measured on `70890c59239d` (`nakkash check --mem-mib 512 --stats`, macOS release build):
  - Full scene: wall `7.81 s → 3.38 s`, peak resident `5149.0 MiB → 381.3 MiB`, working grids `4096.0 MiB (3584.0 MiB over budget) → 190.9 MiB (0.0 MiB over budget)`.
  - Isolated `l0`: wall `4.02 s → 0.06 s`, peak resident `5122.2 MiB → 115.1 MiB`, working grids `4096.0 MiB (3584.0 MiB over budget) → 72.0 MiB (0.0 MiB over budget)`.
- Initial targeted Colab fidelity (before `SpillPasses`) caught `m798` (`0.0093 → 0.0097`, `failing 0.0862 → 0.1106`), directly motivating `SpillPasses`. Final targeted Colab fidelity is recorded in the sprint log.

**Consequences.** Shrunk `whole_scale`, 3D projected, extruded solid, crossing, and pinned layers with far-reaching spilling effects allocate buffers proportional to what later effects and intermediate blur passes actually read instead of hitting `MAX_SIDE = 8192`, preventing multi-gigabyte working grids and preserving full buffer scale. Multi-pass transparent blurs and shifted soft shadows remain exact without changing CPU or GPU blur kernels. `turbulent-displace` remains non-spilling because its default `Pinning::All` reads `layer_box`.
