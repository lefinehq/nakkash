### D509. Sharp drop shadows truncate their layer offset toward zero

**Status:** accepted, 2026-12-28.

**Context.** `shadow_steps` in `crates/nakkash-raster/src/blur.rs` and the `"drop-shadow"` arm of `spill_passes` in `crates/nakkash-raster/src/effect.rs` computed the layer-space displacement directly as continuous floating point:

```rust
Vec2::new(
    f64::from(direction.sin() * distance),
    f64::from(-direction.cos() * distance),
)
```

For sharp (`softness <= 0.0`) drop shadows on diagonal angles, reference renders place the shadow at the per-axis integer-truncated layer-space offset before applying the layer transform, rather than the continuous floating-point offset, rounded offset, or canvas-space truncated offset:

- `m756` (`5 px` at `135°`, `scale = 1.57`, uncollapsed text comp):
  - `f06` (`t = 2.50s`): continuous `drawn = 0.045177` (`mae = 0.00156`), layer `trunc` `(3, 3)` `drawn = 0.023758` (`mae = 0.00083`, `-47%`), layer `round` `(4, 4)` `drawn = 0.073836`.
  - `f08` (`69689 px`): continuous `0.045240`, layer `trunc` `0.023645`, canvas `trunc` `0.024910`, layer `round` `0.074390`.
  - Across non-empty frames `f03..f11`, `mean_drawn` drops from `0.04762` to `0.02939` (`-38%`, `-47%` on settled `f04..f09`).
- `m847` `f07` (`5 px` at `135°`, `scale = 1.0`, opaque region `1077 px`): continuous `0.09786`, layer `trunc` `0.05278` (`-46%`), layer `round` `0.16061`.
- `m816` (`5 px` at `135°`, collapsed, opaque region): `f05` (`9751 px`) continuous `0.06089`, layer `trunc` `0.05143` (`-15.5%`), layer `round` `0.10646`; `f07` (`8688 px`) continuous `0.09818`, layer `trunc` `0.09302` (`-5.3%`), layer `round` `0.10669`.
- `m773` (`10 px` at `126°` at `scale = 0.866667`, `23 px` at `135°` at `scale = 0.793333`, opaque region): `f07` (`932 px`) continuous `0.048595`, layer `trunc` `0.041294` (`-15.0%`), canvas `trunc` `0.047512`, layer `round` `0.050084`; `f10` (`12831 px`) continuous `0.093665`, layer `trunc` `0.091833` (`-2.0%`), canvas `trunc` `0.097101`, layer `round` `0.094655`.

Soft (`softness > 0.0`) drop shadows do not benefit from truncation:
- `m738` `f07`: continuous `0.106003` vs truncated `0.106022` (`+0.000019`).
- `m548` `f07`: continuous `0.084219` vs truncated `0.084385` (`+0.000166`).

**Decision.** Add `blur::drop_shadow_towards(direction_deg, distance, softness) -> Vec2` in `crates/nakkash-raster/src/blur.rs`:
- When `softness <= 0.0`, truncate both layer-space offset components toward zero via `raw.x.trunc()` and `raw.y.trunc()` before multiplying by the linear part of the layer transform.
- When `softness > 0.0`, keep the continuous floating-point layer-space offset.
- Update `shadow_steps` to accept `truncate_sharp: bool`; `drop_shadow_plan` passes `true`, while `inner_shadow_plan` passes `false` so inner shadows retain their continuous offset.
- Reuse `blur::drop_shadow_towards` in `spill_passes` (`crates/nakkash-raster/src/effect.rs`) so spill-pass planning matches the rendered offset.
- Leave blur sigma, `linear * towards.to_point()`, `Edges::Transparent`, and `shadow_reach` unchanged. The GPU shadow path consumes `Shadow.offset` directly from `drop_shadow_plan`, so no shader change is required.

**Why.** `m756` (`scale = 1.57`), `m773` (`10 px` at `126°` yielding `(8.09, 5.88) -> (8, 5)` vs rounded `(8, 6)`), and `m847` (`scale = 1.0`) separately distinguish per-axis truncation toward zero in layer space from continuous float, rounding, and canvas-space truncation. Sharing `drop_shadow_towards` keeps rendering and spill-pass planning in sync while preserving soft drop shadows and inner shadows.

**What is verified.**
- Unit tests in `crates/nakkash-raster/tests/unit/blur.rs` verify `135° / 5 px / 0` at `1×` (`(3, 3)`) and `1.57×` (`(4.71, 4.71)`), `126° / 10 px / 0` (`(8, 5)`), all four diagonal quadrants, all four cardinal axes, and continuous offsets for soft drop shadows and sharp inner shadows.
- GPU parity tests in `crates/nakkash-gpu/tests/parity/effects.rs` add `#[case::sharp(135.0, 5.0, 0.0, 0)]` and `#[case::sharp_alone(126.0, 10.0, 0.0, 1)]` to `drop_shadows_match`.

**Consequences.** Sharp (`softness <= 0.0`) drop shadows on diagonal or non-axis-aligned angles snap their layer-space offset toward zero before scaling, matching reference placement on CPU and GPU. Compat snapshots whose fixtures use sharp `drop-shadow` effects (`compat__v1__effects.snap` and `compat__v1__styles.snap`) update accordingly.
