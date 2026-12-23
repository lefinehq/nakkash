### D335. An effect reads the whole canvas of a composition past the frame

**Status:** accepted, 2026-12-23.

**Context.** A shape, text or sphere layer has no box of its own, so an effect that tiles, wraps or mirrors its layer's
box meets the canvas of the composition the layer sits in ([D209](D209-a-layer-without-a-box-meets-the-canvas-it-sits-on.md)).
Two things still followed the frame instead when that composition landed partly past the frame's edges:

- The layer was drawn on the frame's own grid. What lay past the edge was never drawn, and an effect that brings it
  back into the frame read nothing there. A layer with a box is drawn whole in this case, and one whose effects read a
  few px round each px gets a wider grid; a layer without a box whose effects read all of it got neither.
- `linear-wipe`, `venetian-blinds`, `mosaic`, `starfield`, the maps of `lens-blur`, `compound-blur` and
  `time-displace`, and the effects that fill the layer's box (`set-matte`, `shift-channels`, `channel-combiner`)
  measured from the grid, not from the composition's canvas.

The fuzz relation `translate` ([D103](D103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and.md)) found the
first: a star under `motion-tile`, moved 3 px across and 2 down with its composition, lost two rows of every tile
(255 levels apart).

**Decision.** A flat layer without a box is drawn on a grid widened to hold the canvas it sits on whenever one of its
effects reads its whole box. The box every effect of such a layer meets is that canvas, asked in one place
(`Space::layer_box`). A canvas that would need a grid longer than 8,192 px either way, the longest side a projected
layer's buffer takes, is drawn on the frame's grid as before, so a composition scaled up hugely does not take
memory without bound.

**Rejected.** Drawing such a layer as a plane of its own, as a layer with a box is. It would resample what a grid moved
by whole px holds exactly.

**Consequences.** In the root composition the canvas is the frame, and nothing changes unless another effect or motion
blur had widened the grid; the box is then the canvas rather than the widened grid. A layer seen through a camera
still meets the grid. Measured on the 26 corpus samples that put one of these effects on a layer without a box, and
the canaries: no scored sample's content error moves. Of the excluded samples m591 gets better (all 0.0501 → 0.0492,
settled 0.0618 → 0.0610) and m608 slightly worse (settled 0.4009 → 0.4010).
