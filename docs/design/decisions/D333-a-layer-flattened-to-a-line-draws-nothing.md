### D333. A layer flattened to a line draws nothing

**Status:** accepted, 2026-12-22.

**Context.** A transform can lay a layer onto a line or a point: a scale of 0 one way or both, or a turn edge-on, such
as the one a child of a directional light takes. Such a layer covers no pixels, but its effects still ran over the
whole canvas. They measure in the layer's own coordinates, so they invert its transform, and this one has no inverse:
the way back is infinite or not a number. [D332](D332-non-finite-pixel-samples-read-as-transparent.md) keeps such
values out of the pixels in the places where the fuzzer's `lens-blur` and `light-burst` crash met them. The effects
still ran, though, and those that paint without reading the layer went wrong in plain sight: `solid-composite` filled
the canvas from a layer scaled to 0.

**Decision.** A layer whose transform flattens it draws nothing, its effects included, as a transparent layer does. A
stencil still keeps nothing of what is below it. A filter or adjusting layer that is flattened covers nothing, so it
applies nowhere, with or without content of its own. A transform flattens when the size of its determinant is below the
smallest step of a 64-bit number at 1 (2.2e-16), the limit the engine already uses when it lifts layers out of a
collapsed composition ([D312](D312-an-adjusting-layer-in-a-collapsed-composition-adjusts-what-is-below-it.md)). The
rule is in the painter, before any effect runs, so it holds on the CPU and the GPU alike.

**Rejected.** A guard in each effect. More than forty places in the effects invert the transform, and each new one
would have to remember it.

**Consequences.** An adjusting layer without content applies everywhere at any scale above the limit and nowhere at 0.
Layers seen through a camera already drew nothing when edge-on and are unchanged.
