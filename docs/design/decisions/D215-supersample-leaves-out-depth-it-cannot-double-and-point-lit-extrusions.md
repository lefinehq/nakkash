### D215. Supersample leaves out depth it cannot double and point-lit extrusions

**Status:** accepted, 2026-12-17.

**Context.** The fuzz relation `supersample` moves every root layer into a composition, shows it collapsed at twice its size on a canvas twice the size, and compares the result averaged over 2 × 2 blocks with the scene ([D103](D103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and.md)). Two reduced scenes reported it broken. In `1c757d2f4d40` a sphere of 139 px fills a 64x97 canvas: at its size the default camera is inside it and draws nothing, while in the doubled scene it is outside and sees the sphere. In `1235e9b7089f` a line of type is extruded 14494 px back and lit by a point light: a mean of 1.16 against the rule's 0.5.

**Decision.** `supersample` makes no scene when:

- the root's camera draws a 3D layer: one in the root, or in a composition a collapsed instance draws, through any chain of collapsed instances;
- an `extrude` effect is lit by a point light (`light-type` `point`).

**Why.** Twice the px double a layer's width and height, not its depth. The doubled instance is 2D, so the camera, twice as far back, sees a solid half as deep. A `3d` instance with `scale-z` 2 draws a 3D layer of the root exactly as at its size (the sphere: no px apart). But that `scale-z` does not reach through a 2D collapsed instance below it, so a sphere such an instance hands to the root's camera still differs everywhere. The root case was already left out by [D212](D212-a-layer-the-format-reads-as-3d-stays-in-the-root.md), which is why `1c757d2f4d40` no longer reproduces at the wave tip. The collapsed case was not, and this decision closes it. An uncollapsed composition draws its 3D layers through its own camera on its own px, and stays compared.

Near an extrusion's vanishing point, one px of the grid holds a long run of the solid's depth. A distant light, or none, shades that run alike all along; a point light shades each point of it from a different side, faster than the px's subsamples follow. Twice the px sample the run differently. On a line of type pushed 3000 px back, a distant light or none gives a mean of 0.22 and 0.33 % past 32 levels, and a point light gives 2.73 and 0.57 %. At 300 px back, all three are 0.03 with none past. A single word, a rect or a triangle holds at any depth.

**What is verified and what is derived.** Verified: both scenes are fuzz cases `relation-supersample-1235e9b7089f` and `-1c757d2f4d40`, both `fixed`, and the relation makes no scene of either. Unit cases cover a point-lit and a distant-lit extrusion and a sphere under a collapsed and an uncollapsed instance. `nakkash fuzz calibrate --relation supersample --seeds 200` tests 200 scenes, 185 of which cannot be made, with none violated. Turning either rule off changes no seed of the 200, so the two rules leave out nothing the first 200 seeds drew. Derived: the cause in the point-lit extrusion is sampling, not a wrong solid. A distant light on the same solid holds.

**Consequences.** The relation no longer reports these two scenes and their kind as broken. A point-lit extrusion and 3D content under a collapsed instance are no longer tested at twice the px. Other relations still test them.
