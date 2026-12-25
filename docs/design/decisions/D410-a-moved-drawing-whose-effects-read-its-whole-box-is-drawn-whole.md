### D410. A moved drawing whose effects read its whole box is drawn whole

**Context.** A layer whose effects read anywhere in its box is drawn on a buffer of the whole box when the box leaves the canvas (`Painter::whole_box`). One with motion-blur moves ([D57](D057-motion-blur-samples-a-layer-motion-over-the-shutter.md)) was not: `whole_box` left it out, and the widened grid ([D206](D206-a-drawing-moved-for-motion-blur-trails-past-its-clip-and-the-canvas.md)) cannot hold what is read anywhere. It was drawn on the canvas's own grid, so what lay past the canvas was missing. A picture whose own box is off the canvas, and which `motion-tile` repeats onto it, drew nothing at all once it had `mblur`. [D342](D342-still-moved-layers-skip-motion-blur.md) mended the same fault for layers that stand still.

**Decision.** `whole_box` takes such a layer too. Its moves become the samples of its projection (`Projection::samples`), which lays the one drawing at each, as motion blur of a 3D layer does. The box its last effect leaves counts among those read, for a move can bring in any part of it. A layer whose drawn box stays on the canvas is drawn as before, and so is one with a corner pin, whose pin lays it at each moment by itself.

**Why.** Motion blur must not decide what is drawn, only where. The two ways to draw a layer then differ in nothing but the number of times it is laid.

**Verified** by the raster test `a_moved_drawing_shows_the_tiles_of_a_box_past_the_canvas`, which drew nothing before.

**Consequences.** Only layers with both motion-blur moves and an effect that reads its whole box, where that box leaves the canvas, draw otherwise.
