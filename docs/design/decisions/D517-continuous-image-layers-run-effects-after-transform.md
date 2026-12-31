### D517. Continuous image layers run effects after their transform

**Status:** accepted, 2026-12-29.

**Context.** Continuously rasterised vector footage layers (`"continuous": true`) stay sharp under large transforms because their outlines are drawn through the layer's transform every frame ([D70](D070-vector-footage-is-drawn-from-its-outlines.md)). However, `nakkash_scene::pin::collapses` only returned `true` for collapsed `comp` layers ([D54](D054-a-collapsed-composition-draws-into-the-canvas-it-sits-in.md)) and flat collapsed `shapes` or `text` layers ([D120](D120-a-collapsed-shape-or-text-layer-runs-its-effects-after-its.md)), leaving `continuous: true` image layers running their effects in layer coordinates before their transform.

In `m803` (`letters`), two continuously rasterised `.ai` ornament layers scale up by `5.336842` (`detail1-ai`) and `3.447953` (`detail1-ai-2`) with `fx: [{"fill": "$accent-3"}, {"glow": 85}]`. Running `glow: 85` in layer coordinates multiplied the glow radius to roughly `454 px` and `293 px` on the canvas instead of `85 px`, washing out the ornament halo. Measuring `m803` `f0008` (`t = 3.50 s`, frame 84) before and after this change cut top flourish MAE (`y = 340..420, x = 580..1340`) from `12.31` to `6.57` (`-46.6%`), bottom flourish MAE (`y = 700..780, x = 580..1340`) from `6.78` to `4.86` (`-28.4%`), and full-frame MAE from `0.00998` to `0.00887` (`-11.1%`), with failing pixels (`>0.025`) dropping from `11.67%` to `9.05%` and every vertical band improving.

**Decision.**
- In `crates/nakkash-scene/src/pin.rs`, `collapses` returns `true` for flat `ContentState::Image` layers when `img.continuous && node.plane.is_none() && !node.fx.is_empty()`.
- In `crates/nakkash-engine/src/render/mod.rs`:
  - `effect_space` returns `Affine::IDENTITY` for `ContentState::Image(_)` so effects run in unscaled composition coordinates (matching collapsed compositions, rather than the `maxuni` scaling used by `shapes` and `text` under D120).
  - `resolve_inputs` lays `Reads::Laid` effect inputs onto the composition canvas (`(Affine::IDENTITY, around)`) for collapsed `ContentState::Image(_)` layers as for collapsed `ContentState::Comp(..)` layers.
- In `crates/nakkash-import/src/map/layer.rs`, after `self.content(...)` emits `"continuous": true` for flat vector footage, set `place.size = place.comp_size` so point, width, and diagonal effect parameters convert against composition coordinates while `anchor` and mask paths continue using `source_unit`.

**Why.**
- Reusing the existing `collapses` path keeps `pin::pins`, `matted`, `blurred`, `echo`, `resolve_inputs`, and `drawing_up_to` consistent: masks still cut in layer coordinates before effects run in composition coordinates, `bounds` is unset on the outer wrapper so `fill` and blurs are not clipped to the layer box, and `finishes`/`matte`/`blend` attach to the outer layer.
- Requiring `!node.fx.is_empty()` avoids wrapping `continuous: true` image layers that carry no effects (preserving their `bounds` and exact display-list shape).
- Using `Affine::IDENTITY` rather than D120's `maxuni` matches the measured `1.0x` composition-space glow radius in `m803`; `maxuni` would leave the `5.34x` and `3.45x` magnification in place.
- 3D `continuous: true` image layers keep effects in their own coordinates before their plane, matching collapsed `shapes` and `text` layers.

**What is verified.**
- Unit tests in `crates/nakkash-scene/tests/unit/pin.rs` verify `collapses` and transformed `corner-pin` boxes for flat, 3D, non-continuous, and effectless image layers.
- Unit tests in `crates/nakkash-engine/tests/unit/render/mod.rs` verify display-list layering, composition-space `drop-shadow` distances, masked `fill`, non-continuous/3D/effectless preservation, and `Reads::Laid` input placement on `continuous: true` vector footage.
- Unit test in `crates/nakkash-import/tests/unit/map/footage.rs` verifies `ADBE Ramp` point conversion against `comp_size` for flat collapsed vector footage while preserving footage coordinates for `anchor` and for non-collapsed or 3D vector footage.

**Consequences.** Flat continuously rasterised image layers with effects evaluate masks in layer space and effects in unscaled composition space, so scaled vector ornaments retain their exact effect radii and point coordinates without regressing unscaled or effectless vector layers.
