### D212. A layer the format reads as 3D stays in the root

**Status:** accepted, 2026-12-17.

**Context.** The fuzz relations `precomp`, `remap-identity` and `supersample` move a run of root layers into a composition shown by one instance ([D103](D103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and.md)), and `reorder` trades two root neighbours. Both pick only layers that read nothing below them in the root, and a 3D layer is not one of them. The relations decided "3D" by the written `3d` key. A light and a sphere are always 3D ([D160](D160-a-sphere-is-a-3d-layer-drawn-exactly-per-px.md)) and are written without it. So a light was moved out of the root and no longer lit the root's 3D text or shape, and a sphere was moved away from the 3D layers and camera it meets in depth. Seven reduced scenes reported this as a broken relation: three `remap-identity`, two `precomp`, two `reorder`. The engine drew every one of them as the format defines it.

**Decision.** A root layer is 3D for these relations when the format reads it as 3D: the `three_d` of the layer `Document` validates, which is true for a layer written `3d` and for every camera, light and sphere. Such a layer is never moved into a composition nor traded with a neighbour.

**Why.** The format already has the rule for which layers are 3D. Reading it from the validated layer, not from the JSON, keeps the relations in step with the format when another kind of layer becomes always 3D. A composition is its own 3D world: lights and cameras outside it do not reach the layers inside, and its layers do not sort in depth with the ones outside. Moving a 3D layer across that edge changes the picture by design, so the relation has nothing to say about it.

**What is verified and what is derived.** Verified: the seven scenes are fuzz cases `relation-remap-identity-*`, `relation-precomp-6adc245a0a9e`, `-c4fb60117f72`, `relation-reorder-5d45cbaffbb0` and `-9669dc98278b`, all `fixed`. Each relation now finds no run or no neighbours to move in them. The three `remap-identity` scenes, replayed by hand, differed only where the moved light or sphere lit or met a 3D layer it had left. Derived: nothing; the change is in the relations' preconditions only and touches no drawing code.

**Consequences.** The relations test fewer scenes with lights and spheres: those layers stay in the root, and the 2D layers around them still move. The fuzz finds no more false relation breaks from them.
