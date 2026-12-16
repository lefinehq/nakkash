### D187. A widened grid holds only what later effects read where the layer draws

**Status:** accepted, 2026-12-16.

**Context.** A flat layer whose effects read round each pixel is drawn on a grid of the canvas's own px, widened past its edges by what the effects read ("a blur past the frame is not cut at its edge"). The widening was the canvas grown by every effect's reach, cut to where the layer draws at *any* step of its effects. A far-reaching effect at the end of the stack (a drop shadow of softness 29 297, say) draws almost everywhere once it has run, so the cut kept nearly the whole reach on every side. Drawn at a quarter of a 116 × 182 canvas, as the check's gates draw a scene, that was a float grid about 20 000 px on a side, 6.9 GB, made once per frame: the scene fuzzer's `stopped by its memory limit` finding (`check` held 9.4 GiB and took 77 s). At full size the same layer passed the 16-bit grid limit and was drawn without the widened grid, so `render` never showed it.

A second fault made a tilted layer draw "anywhere": the extent of a pin (`corner-pin`, `swivel-tilt`) with no box of its own nor the layer's was taken to be the whole plane. The drawing (`Painter::pinned`) pins the box the layer draws before the pin, so the extent did not match what is drawn and widened the grid without limit.

**Decision.**

- The widened grid is worked out step by step. For each step of the effects that run on it, the grid holds the px the effects from that step on read, where the layer draws at that step. The canvas is what is read after the last step.
- That cut applies to the content step and to what an effect that spills makes (`Effect::spills`: glow, drop shadow, directional blur, and Gaussian and box blurs with transparent edges). These read past the grid's edge as clear. What an effect that does not spill makes, such as a blur that repeats its edges, is held as far as anything is read, as before. Such an effect sees where the grid ends, so its grid must not move.
- The extent of a pin with no box of its own nor the layer's is that of the box the layer draws before it, cut by the layer's clip, laid through the pin's map. It is the box the drawing pins. With no layer to take it from (an adjustment layer's effects run on what is below), it may still draw anywhere.

**Why.** A px outside the grid at a step is either not read by any later effect, so it changes nothing on the canvas, or lies where the layer draws nothing then. An effect that spills reads it as clear in both cases, which is what it is or what no one sees. The grid is one rectangle, so the passes of a separable blur keep the same property. An edge-repeating effect would read the grid's last px instead, so for it the old, wider grid stays. The pin's extent now matches the box the drawing uses, so it is a bound on what is drawn, not a guess past it.

**What is verified and what is derived.** Verified by tests:

- A 20 px square with that drop shadow, drawn inside a quarter-scale layer on a 29 × 46 canvas, untilted and tilted, holds less than 64 MiB of working grids (`nakkash-raster` `budget`).
- A shadow cast into the frame from a square off it, with softness reaching far past the frame, is the same moved with its frame on the cut grid.
- The existing edge-repeating blur past the frame still is.
- A boxless layer's swivel tilt has a box extent inside the tilted square's, cut by its clip.

Measured on the fuzzer's repro: `check` went from 77 s and 9.4 GiB to about 1 s and 23 MiB. The fidelity effect is measured on the corpus at landing.

**Consequences.** A layer whose effect spills far no longer costs memory in proportion to its reach. Some layers that passed the 16-bit grid limit before now fit and are drawn on the widened grid rather than the canvas's own, so their edges no longer hang on where the frame ends. The scene fuzzer's `stopped by its time limit` finding (a stack with sharpen 4000, a drop shadow of distance 4000 and a directional blur) still holds 11 GiB on render and is not covered by this record.
