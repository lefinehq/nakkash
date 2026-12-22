### D336. A projected layer blends with the float canvas at `fast` quality

**Status:** accepted, 2026-12-23.

**Context.** The fuzz relation `quality` holds a scene drawn `fast` within 2 levels of the same scene drawn `precise` ([D226](D226-fast-quality-rounds-each-8-bit-product-to-the-nearest-level.md)). Repro `63b6c9d58deb` breaks it by 255 levels: over a white background, a layer laid by `subtract`, then a black 3D rectangle laid by `screen`. A black `screen` changes nothing, and `precise` draws nothing. `fast` draws a black rectangle.

At `fast` the painter draws into the 8-bit context until a layer needs floats. `subtract` is such a mode, so what was drawn so far is moved onto the float canvas and the context starts empty. A later layer that is not `normal` must then be laid on that canvas. Flat layers were. A layer drawn as pixels on the canvas's grid first (a projected layer, a solid, a grid widened past the frame) was not: it was pushed on the empty context with its blend mode, found nothing below, and was later laid over the canvas by `normal`. Its blend mode was lost.

**Decision.** `Painter::blends_with_canvas` says whether a layer's blend meets the float canvas: the canvas holds something, no layer is open in the context, and the mode is not `normal`. Flat layers and layers drawn as pixels (`Painter::lay_drawn`) ask the same function, and both are then laid on the canvas.

**Why.** The two paths had the same question and one of them did not ask it. Laying the pixels on the canvas is what the flat path does and what `precise` does. Drawing the whole frame in floats once a canvas exists would also be right, but it takes away what `fast` is for.

**What is verified.** The repro is a fuzz case with status `fixed`. The raster test `a_layer_blends_with_what_the_float_canvas_holds` lays every blend mode over a `subtract` layer, flat, projected, and projected at half opacity. The projected cases fail without the change.

**Consequences.** `precise` draws exactly as before, since it always lays such layers on the canvas, so the corpus does not change. At `fast`, a frame with a layer laid by a float-only mode or with finishes shows the blend modes of the 3D layers above it.
