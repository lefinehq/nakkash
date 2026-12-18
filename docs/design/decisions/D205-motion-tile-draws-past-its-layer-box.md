### D205. Motion tile draws past its layer's box

**Status:** accepted, 2026-12-16.

**Context.** `motion-tile` repeats the layer's box over `output-width` by `output-height` of it about its middle. It said it reached anywhere, but a layer's clip only grows for effects that grow the box ([D172](D172-text-layers-collapse-their-effects-and-repeat-tile-grows-their-ink-box.md) and `repeat-tile` before it). An uncollapsed composition is clipped to its canvas, so the tiles past its canvas were cut away again, and only the one tile on the canvas showed.

m773's background is a 50 by 100 composition of two crossed lines, tiled 3870 % by 1130 % to fill the 1920 by 1080 frame as a diamond lattice. We drew one 50 by 100 cross in the middle of the frame, where the layer's subtracted mask hides it, so no lattice showed at all.

**Decision.** `motion-tile` grows the layer's box to its output box: `output-width` by `output-height` of the box about its middle (`Reach::Grows(Growth::To(motion_tile_box))`). That box is the one the effects after it see, and the clip a composition's layer shows within. An output smaller than the box shrinks it.

**Why.** The original draws the tiles over the output area whatever the layer's size: that is what the output parameters are for. Growing the box is how `repeat-tile`, `lens-distortion` with `grow` and `bezier-warp` already reach past it, so the clip, the effect's extent and the effects after it follow one rule. Layers without a box of their own (shapes, text) are unchanged: they already reached anywhere.

**What is verified and what is derived.** Verified by the render test `motion_tile_shows_its_tiles_past_the_clip_over_its_output`: a 2 by 2 canvas clipped to itself and tiled three times each way shows every tile's white column across 6 px, and nothing past the output. The `v1/effects` compat snapshot changes on its 3 by 2 motion tile. Derived from the corpus: m773 all 0.0191 → 0.0165.

**Consequences.** Compositions tiled past their canvas show their tiles. Measured on the 25 samples with `motion-tile`, m769 and the canaries against a copy of the ledger: no content error is worse. m773 all 0.0191 → 0.0165, m816 0.0891 → 0.0814; among the excluded samples m591 0.1215 → 0.0613 and m578 0.4988 → 0.4342. The only `worse:` lines are failing shares: m563 settled +0.0002, and the excluded m578 and m580.

**Not now.** m773's lattice still fades in a little faster than the reference's towards the middle (row 540, from the left edge: 30 14 7 2 against 37 20 13 6), a question of the mask's feather, not the tiles.
