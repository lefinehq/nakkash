### D206. A drawing moved for motion blur trails past its clip and the canvas

**Status:** accepted, 2026-12-17.

**Context.** A `comp` layer, or one with effects, that has `mblur` is drawn once at the frame and moved to where each moment of the shutter puts it ([D57](D057-motion-blur-samples-a-layer-motion-over-the-shutter.md)): the rasteriser averages the drawing laid at each of its moves (`Layer::motion`). Two things cut that average short:

- The layer showed within its clip at the frame's place. A composition's layer is clipped to its canvas, so its edges could not trail past where they stand at the frame: a fast slide showed a hard edge on the side it leaves, with the blur only inside it.
- The drawing that is moved was made on the canvas's grid. What lies past the canvas's edge was never drawn, so a move that brings it in brought in nothing. A layer half off the frame and moving towards it darkened towards the frame's edge, by half at the edge.

m839's slide transitions show both. `travel3`, a full-frame composition with motion blur, slides in from the right at 4420 px/s, 74 px a frame at a 180° shutter. The reference trails its left edge about 37 px over the composition leaving on its left, and shows no change at the frame's right edge. We showed a hard left edge with the blur inside it, and a dark band over the right 36 px of the frame that went down to half brightness.

**Decision.** A layer with motion-blur moves shows within no clip of its own: its content is cut to its clip before its effects run and it is moved (as for an effect that draws beyond the box), and each move takes that cut drawing, edges and all. Its drawing is made on a grid widened past the canvas by what its moves bring onto the canvas (`Painter::widened_grid`, as for effects that read past the canvas), and the moves are laid on that grid.

**Why.** The moves stand for the layer at the shutter's moments. At each moment the layer, clip and all, stands where that move puts it, so what it shows is the union of where its clip stands then, not where it stands at the frame. Likewise, what a move brings onto the canvas is what the layer draws there at that moment, wherever it lies at the frame. Cutting the content first and widening the grid are the mechanisms effects that grow the box or read past the canvas already use, so motion blur follows the same rule.

**What is verified and what is derived.** Verified by the raster tests `a_clipped_layer_moved_for_motion_blur_trails_past_its_clip` (a 100 px cut moved 20 px either way shows half coverage 10 px past each edge, and nothing past the cut's trail) and `a_layer_moved_for_motion_blur_brings_in_what_lies_past_the_canvas` (a 200 px layer on a 100 px canvas, moved 20 px either way, stays opaque at the canvas's edge, with or without a clip). Both fail without the change. Derived from m839, comp frame 270: across the seam (x 1436–1508) our columns now come within 1–3 of 255 of the reference (they were up to 31 off), and the right 36 px within 1 (they were up to 18 off).

**Consequences.** Measured on the 25 samples with `mblur` and the canaries, against the same build without the change: only m545 (all 0.2910 → 0.2907) and m839 (0.0170 → 0.0170, failing 24.40 % → 24.41 %) move, and no content error is worse. The corpus samples few frames during fast motion-blurred moves. On m839, the frame that shows the effect is drawn 0.27 frame late (see below). With the parked frame-time change D192 applied locally, the fix takes m839 from 0.0106 to 0.0103 (failing 19.22 % → 19.02 %, settled 0.0116 → 0.0113).

**Not now.** The corpus draws m839's references at 15/29.97 s steps on a 30 fps composition, so its frame 19 is drawn 0.27 frame late and the seam stands about 40 px from the reference's. That is the frame-time question parked as D192, not this one. D192 alone takes m839 from 0.0170 to 0.0106.
