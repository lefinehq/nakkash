### D307. A composition remapped to its end draws no background

**Status:** accepted, 2026-12-21.

**Context.** A remap may show a composition's very end, its last moment included, where the layer's own time cannot ([D62](D062-a-layer-may-remap-the-time-of-its-content.md)). There only the layers whose span runs past the end are drawn; one whose span ends with the composition is not, as at any moment past a span. A nested composition's background (`bg`) was drawn at every moment the composition was, its end included. The fuzz relation `remap-identity` found it (`111b2aa6c04f`, first seen at `18f8e017`): a 3-frame composition with a white background and no layers, shown in a 4-frame scene. At frame 3 the layer without a remap showed nothing, since the composition had ended. With a remap that maps each moment of the layer to itself, the same frame showed the composition at its end, and its background drew it white.

**Decision.** A nested composition's background lasts the composition's length, as a layer without a span does: at its very end, reached only by a remap, it is not drawn. At every moment before the end it is drawn as before.

**Why.** The background is the composition's own fill over its whole length. Drawing it at the end, where every layer that lasts the length is gone, made a remap to the end show a full frame of the background where the same layer without the remap shows nothing. D62 holds a composition at its end so that layers whose span runs past it stay; nothing else was meant to.

**Consequences.** A remap to a nested composition's end draws only its layers whose span runs past the end. The import writes a background only on the root composition, so no imported project changes. The repro is the fuzz case `relation-remap-identity-111b2aa6c04f`, status `fixed`. The unit test `a_comp_remapped_to_its_end_draws_no_background` fails at its end case without the change.
