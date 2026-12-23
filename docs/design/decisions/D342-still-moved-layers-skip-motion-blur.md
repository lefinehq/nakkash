### D342. Still moved layers skip motion blur

**Status:** accepted, 2026-12-21.

**Context.** In [D211](D211-motion-blur-blurs-motion-only.md), motion blur stopped averaging moments when every sampled moment of a layer drew alike. That shortcut only covered the branch of `blurred` that redraws a layer at each moment of the shutter (`!moved`). The `moved` branch — used for every motion-blurred maskless image, composition, or layer with non-timed effects ([D057](D057-motion-blur-samples-a-layer-motion-over-the-shutter.md)) — always populated `Layer::motion`, corner-pin moments ([D089](D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md)), or `Projection::samples` even when the layer did not move over the shutter.

Non-empty `Layer::motion` broke the fuzz relation `still-blur` on two reduced scenes:

- `67e37ec5bfc6` (`rect` `94x234`, `scale: [3, 1]`, `fx: [{"lens": 11348}]` on `152x234`): `Painter::whole_box` returns `None` whenever `layer.motion` is non-empty, so the blurred layer clipped its off-canvas rectangle to the canvas instead of drawing on its whole box.
- `146bdb22b83d` (`rect` `172x184`, `fx: [{"corner-pin": [0, 0]}, {"glow": 271}, {"color-key": "#000000"}]` on `308x246`): `Painter::widened_grid` returns `None` for pinned layers whenever `layer.motion` is non-empty ([D206](D206-a-drawing-moved-for-motion-blur-trails-past-its-clip-and-the-canvas.md)), so the post-pin glow was clipped to the canvas before `color-key`.

**Decision.** Check for stillness in the `moved` branch of `blurred` (`crates/nakkash-engine/src/render/mod.rs`) before attaching motion-blur data:

1. For a 3D projected layer, collect the shutter homographies; if all `n` moments exist and equal `drawn.projection.matrix`, return `drawn` with empty `projection.samples`.
2. For a 2D moved layer, evaluate the `n` shutter moments once and check `transforms_still` (every `m.node.transform == frame_node.transform`) and `pins_still` (every pin at each moment matches `frame_node.pins`, applying the same fault/`fx` fallback as `effect::with_moments`). When both hold, return `drawn` with empty `motion` and unchanged `effects`.
3. When only a pin moves (`transforms_still && !pins_still`), keep `vec![Affine::IDENTITY; sampled.len()]` in `motion` (avoiding floating-point noise and singular inverses while preserving `widened_grid`'s guard and `pinned`'s move/moment length invariant) and attach `effect::with_moments`. When only the transform moves (`!transforms_still && pins_still`), skip `with_moments` and compute `motion` as before.

**Why.** A still layer drawn once with motion blur enabled should follow the exact same rasterization path — whole-box rendering, widened grids, and un-sampled projections — as without blur, while avoiding redundant identity moves and moment resampling. When a transform or pin actually moves over the shutter, motion blur behaves unchanged.

**Verified.** Before the fix, both `146bdb22b83d` and `67e37ec5bfc6` reproduced `relation still-blur` with status `open`. After the fix, both replay as `fixed` in `nakkash-fuzz --test cases`. Engine unit tests check bit-identical output for both repros and a still 3D effected layer (plus empty `motion` / `projection.samples`), and confirm an animated corner pin still blurs.

**Consequences.** Still motion-blurred images, compositions, effected layers, and 3D planes draw bit-identically to their unblurred counterparts and skip per-moment homography/pin resampling in the rasterizer. No change to layers that move or animate pins over the shutter.
