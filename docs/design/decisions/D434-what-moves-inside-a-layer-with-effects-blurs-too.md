### D434. What moves inside a layer with effects blurs too

- **Decision:** a layer with `mblur` and effects blurs what moves inside it: its shapes, its glyphs under an animator, and its masks. What they draw is averaged over the shutter's moments, each cut by the masks of that moment, and the effects then run once, over the average.
  - The layer's own move is laid after its effects, as before ([D57](D057-motion-blur-samples-a-layer-motion-over-the-shutter.md)). A collapsed shape or text layer runs its effects where it has landed ([D120](D120-a-collapsed-shape-or-text-layer-runs-its-effects-after-its.md)), so its moments hold its move too.
  - A mask that moves on a composition's layer blurs in the same way. The composition's own layers still blur by its own shutter.
  - Nothing changes for a layer whose content and masks stand still over the shutter, nor for one whose corner pin moves while it is collapsed.
- **Why:** such a layer was drawn once, at the frame, and only moved to each moment. A box growing in width with a `fill` on it had sharp sides, while the same box without the effect was blurred. In `m749` the original's sides are blurred.
- **Why the effects run once:** an effect at every moment costs as much again for each of up to 32 of them, and the original doesn't run effects at moments between frames either ([D211](D211-motion-blur-blurs-motion-only.md)).
