### D275. Contour strokes read the level only within the layer's box

**Status:** accepted, 2026-12-20.

**Context.** `contour-strokes` traces where a channel of the layer's drawing crosses `threshold`, by marching squares over the px of the grid it runs on, and counts the px past that grid as below the threshold so every contour closes. The grid is not always the layer's box. A layer inside the canvas runs its effects on the canvas's grid; a layer whose box leaves the canvas, under an effect that reads its whole box, is drawn on a plane of that box ([D209](D209-a-layer-without-a-box-meets-the-canvas-it-sits-on.md) names the case). At a threshold of 0 every px is at or above it, the clear ones too. So the contour of a layer inside the canvas ran round the canvas, and the contour of the same layer moved past the edge ran round its box.

The fuzz relation `translate` caught it: a 313 × 1 rect under `contour-strokes` at threshold 0 (`relation-translate-contour-strokes-edge`, open since D209; the Colab campaign found it again as `9d5cecb59878`). In place, its 32 strokes followed the canvas's border and crossed the rect only near its ends; moved 3 px across, it crossed the canvas's edge and its strokes ran along the whole rect.

**Decision.** `trace` reads only the samples a `held` predicate keeps; the others count as 0 and below the threshold, as the samples past the grid do. `contour_strokes` keeps the px whose centres lie in the layer's box (`distort::layer_box`: its own box, the canvas it sits on for a layer without one, else the grid), seen through the layer's transform.

**Why.** Past its box a layer draws nothing: the level there is not the layer's, whatever grid the effect happens to run on. Taking the box makes the contours the same on any grid that holds it, which is what the relation asks. The original works on a buffer of the layer's box, so its contours never pass the box either. Moving the layer onto a plane of its box every time instead would cost a buffer per layer for an effect that only needs to know where the box ends.

**Consequences.** Above a threshold of 0, without `pre-blur`, nothing changes: past its box a layer is clear, and every channel of a clear px is 0. A blurred level near the box's edge now stops at the box, as the original's does. In the corpus only m798 uses `contour-strokes`, at the default threshold with no blur. The fuzz case flips to `fixed`; the raster test `at_a_threshold_of_0_the_contour_follows_the_layers_box_not_the_grid` fails without the change.
