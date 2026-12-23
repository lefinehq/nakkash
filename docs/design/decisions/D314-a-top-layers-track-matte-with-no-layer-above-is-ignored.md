### D314. A top layer's track matte with no layer above is ignored

**Status:** accepted, 2026-12-21.

**Context.** A layer's track matte is the layer its file names or, in files that name none, the layer just above it. The import reported "a track matte without its matte layer" when there was none and drew the layer unmatted. m840 has one such gap: its title composition's top layer, a fading copy of the title text, keeps an alpha matte setting from where it was duplicated, but its file names no matte layer and no layer is above it. That gap was m840's only one.

**Decision.** When a layer's file names no matte layer and the layer is its composition's top layer, the import leaves its track matte out and reports nothing. It draws the layer unmatted, as before. A matte layer the file names that the composition does not have is still reported.

**Why.** The original takes a track matte from the layer above and has none to take here, so it draws the layer as if it had no matte. Measured on m840 against its reference: drawn unmatted, all content_error 0.0038; drawn as nothing, as a matte with no ink would leave it, 0.0049.

**Consequences.** m840 has nothing unsupported; its numbers do not change (all 0.0038, settled 0.0030). The test `a_top_layers_track_matte_with_no_layer_above_is_left_out` imports a top layer with a matte, a layer matted by the one above and one naming a missing matte layer.
