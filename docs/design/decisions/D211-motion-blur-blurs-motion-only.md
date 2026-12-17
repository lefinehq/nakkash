### D211. Motion blur blurs motion only

**Status:** accepted, 2026-12-17.

**Context.** A layer with motion blur that is not moved, and is drawn again at each moment of the shutter ([D57](D057-motion-blur-samples-a-layer-motion-over-the-shutter.md)), did not always draw as it does without blur. The fuzz relation `still-blur` found six reduced scenes. There were three causes.

- A translucent shape (opacity 0.79). Each moment adds `1/n` of its opacity in floats, and the sum is rounded to 8 bits once. The layer drawn at the frame goes through the 8-bit pipeline. These two roundings disagree by one level at about one edge px in a million.
- A sphere with `add-noise`. A sphere is drawn again at each moment ([D160](D160-a-sphere-is-a-3d-layer-drawn-exactly-per-px.md)), with its effects read at that moment's time. Noise draws a new pattern for every time, so the blurred sphere averaged 16 patterns into a grey smear.
- A sphere lit by a light whose span starts inside the shutter. Its lighting does change over the shutter. The layer does not stand still, so the relation should not have picked it.

**Decision.**

1. When a layer is drawn again at each moment, its own time and its effects' values are those of the frame. Only what the layer, its masks, shapes, glyphs and 3D view do moves over the shutter. A layer with a timed effect, such as particles, still runs at each moment's time.
2. When every moment draws alike, as the raster identity of each moment tells ([D90](D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md), `node_identity`), the layer is drawn once, as the frame draws it, not as a sum of shares.
3. The relation `still-blur` picks a sphere or a `3d` layer only when every camera and light in its list stands still and has no span.

**Why.** The reference renderer's layer motion blur samples the layer's transform, masks and shape paths over the shutter. It does not run effects again at subframe times. A per-frame effect such as Noise shows its frame's pattern, not an average. A layer that does not move is the same picture at every moment, so its blurred frame is its frame, to the bit. Comparing identities is exact: two identities that are equal draw the same pixels, so the shortcut never changes a frame that moves.

**What is verified and what is derived.** Verified: the six reduced scenes are fuzz cases `relation-still-blur-*`, all `fixed`. Two of them (`4092b6d11e22`, four-color on a sphere; `730f3d6a594b`, glow on text) no longer reproduced on the wave branch before this change. The rotating-light scene `dbd68aecfe21` differed only by the rounding of cause 1. A new engine test checks the translucent shape and the noisy sphere at both qualities. `glyphs_an_animator_moves_in_depth_take_moments_by_their_own_travel` now expects glyphs an animator leaves in place to be drawn once. Derived: what the reference renderer does with effects under layer motion blur, from its documented behaviour rather than a reference render.

**Consequences.** A still blurred layer costs one drawing, not `n`. For each layer drawn at each moment, the shutter now hashes the drawing of every moment, which costs much less than drawing it. A sphere or solid with an animated effect shows the effect at the frame's value rather than its average over the shutter. Full corpus against a copy of the ledger: see the commit's event.

**Not now.** Whether a light that comes on within the shutter lights the moments before it does is still open. The engine lights each moment by the lights of that moment.
