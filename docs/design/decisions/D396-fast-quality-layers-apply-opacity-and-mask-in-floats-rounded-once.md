### D396. `fast` quality layers apply opacity and mask in floats rounded once

**Status:** accepted, 2026-12-25.

**Context.** The fuzz relation `quality` holds a scene drawn `fast` within 2 premultiplied 8-bit levels of `precise` ([D301](D301-fast-quality-rounds-each-8-bit-product-to-the-nearest-level.md), [D364](D364-quality-compares-premultiplied-channels-and-skips-alpha-cuts.md)). Repro `ecfd173b523c` (`text: "Away the"`, `Inter Variable 56`, `#FFFFFF` background, a word-range `blur-x` animator, and a `wiggly` `subtract` animator with `opacity: 0.99` and `stroke: "#FFFFFF"`) fails the rule on frame 10 by 3 levels (`mean: 0.00019133`, `past: 3.616898e-7`; frames 2, 4, 9, and 10 also reach 3 levels).

Inspecting `vendor/vello_cpu/src/fine/mod.rs` showed that `Fine::layer_fill` ran three separate 8-bit passes for `U8Kernel`:

1. `Fine::opacity` quantized `opacity: f32` to 8 bits via `u8x16::from_f32` (`(opacity * 255.0 + 0.5) as u8`), introducing up to half a level of systematic bias before multiplying (for example, `0.99 * 255 = 252.45 -> 252` and `0.9975 * 255 = 254.36 -> 254`), then rounded `source * op_u8 / 255` to `u8`.
2. `Fine::mask` ran a second 8-bit `apply_mask` rounding pass when a layer mask was present.
3. `alpha_composite_buffer` or `blend` ran a third rounding pass onto `target` (and for non-`normal` blends, [D310](D310-fast-quality-lays-a-blend-in-floats-and-rounds-it-once.md)'s `lowp::blend::mix_and_compose` immediately unpacked `source` back to `f32`).

Even without blur, `ecfd173b523c` at `opacity: 0.99` had `-1` alpha drift on 223 pixels (versus `+1` on 17) and hit 3 levels at `opacity: 0.995` on frame 2 (`P=216`, `F=219`). Nested translucent layers (`opacity: 0.99`, black ellipse over `#FFFFFF`) drifted downward by 1, 2, 2, 3, 4, and 5 levels at depths 1 to 6.

**Decision.** Add `FineKernel::composite_layer` (`vendor/vello_cpu/src/fine/mod.rs`) with a default implementation identical to the existing `opacity` + `mask` + composite path so `F32Kernel` (`Quality::Precise`) is untouched. Override it on `U8Kernel` (`vendor/vello_cpu/src/fine/lowp/mod.rs`, `vendor/vello_cpu/src/fine/lowp/blend.rs`):

- When `opacity == 1.0 && mask.is_none() && blend_mode == BlendMode::default()`, keep the existing `alpha_composite_buffer` fast path.
- Otherwise, unpack `source` and `target` to `f32`, multiply by `opacity: f32` directly (no 8-bit quantization of `opacity`), apply any layer `Mask` (returning `0` outside its bounds, matching the existing layer-mask path), apply optional strip coverage `alphas`, perform normal source-over or `highp::blend::mix` + `ComposeExt::compose` in `f32`, and round to `u8` once.

Every change in `vendor/vello_cpu` is marked `Changed for nakkash (D396)`.

**Why.** Eliminating the premature 8-bit quantization of `opacity` and fusing opacity, mask, and compositing into one float pass matches [D310](D310-fast-quality-lays-a-blend-in-floats-and-rounds-it-once.md) for all translucent and masked layers without turning the canvas itself into floats or changing `open == 0` versus nested layer behavior. Opaque, unmasked `normal` layers keep the integer fast path.

**Consequences.** `Quality::Precise` is untouched, so delivered frames and corpus fidelity do not change. Measured on `nakkash probe` (`fast: true`, `level: 2`):

- `ecfd173b523c` frame 10 (the recorded case): `largest 3 -> 2`, `mean 0.00019133 -> 0.00015589`, `past 3.62e-7 -> 0.0`.
- `ecfd173b523c` frame 9: `largest 3 -> 2`, `past 3.62e-7 -> 0.0`.
- `ecfd173b523c` without blur, `opacity: 0.995` frame 2: `largest 3 -> 2`, `past 3.62e-7 -> 0.0`.
- Nested `opacity: 0.99` black ellipse over `#FFFFFF`, depths 1 to 6: `largest 1, 2, 2, 3, 4, 5 -> 0, 1, 1, 2, 2, 3`.
- Remaining limitation (not changed here): `ecfd173b523c` frames 2 (`2` pixels) and 4 (`1` pixel), synthetic text at exact `opacity: 242/255` with `blur-x: 1.54`, and a `400x400` stroked ellipse at `opacity: 252.45/255` with `blur-x: 1.54` still reach `3` levels over `#FFFFFF`, where `out = 255 + c - a` adds opposite-sign rounding errors across the separate 8-bit buffers of stroke/fill, the child opacity layer, the blur input, and `Pixels::to_pixmap()` in `draw_pixels`. Avoiding `to_pixmap()` in `draw_pixels` would force the whole frame onto the float canvas at `fast` quality and is left out of scope here.

`relation-quality-ecfd173b523c` is committed with status `fixed`. Unit tests cover `blend::composite_layer` against the `highp` float equations rounded once (including out-of-bounds mask sampling), nested translucent layers, a translucent stroked layer over white, and a matte smaller than the frame.
