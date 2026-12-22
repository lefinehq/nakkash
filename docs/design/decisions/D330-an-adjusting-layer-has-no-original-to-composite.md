### D330. An adjusting layer has no original to composite

**Status:** accepted, 2026-12-22. Refines [D168](D168-composite-original-blends-a-layer-with-its-pre-effect-original.md).

**Context.** `composite-original` blends a layer's pixels from before its effects back with their result. On a filter or
adjusting layer D168 took what lies below the layer as that original, without a reference for it. m593's transitions
have an adjusting layer that runs a tile shift, a tint, an emboss, `composite-original` in `overlay` and the shift back,
and lands in `hard-light`. Once the shift has come to rest the emboss is an even middle grey. Overlaying the picture on
that grey gives the picture back, and `hard-light` then laid the picture on itself: the whole frame gained contrast for
as long as the transition lasted and lost it in one frame at its end. The preview shows no such step.

**Decision.** The original of a filter or adjusting layer is empty, because such a layer draws nothing of its own. What
lies below it is only what its effects start from. The blend modes, `in-front` and `behind` therefore leave the result of
the effects before them as it is. In m593 the middle grey stays, and `hard-light` with middle grey changes nothing.

**Measured** (mean content error):

| Sample | Original is what lies below | Original is empty |
| --- | --- | --- |
| m593, all frames | 0.0248 | 0.0139 |
| m593 at 2.5 s | 0.0800 | 0.0142 |
| m593 at 3.0 s | 0.0949 | 0.0064 |
| m593 at 9.5 s | 0.0923 | 0.0269 |
| m774, all frames | 0.0434 | 0.0361 |

- m774 is an independent witness from another project: its adjusting layer screens the original over a radial blur and
  curves. All 20 of its frames get better.
- The adjusting layer in m593 does draw. Hiding it gives 0.0166 at 2.5 s and 0.0368 at 2.0 s, against 0.0142 and 0.0327
  with it: its colour fringes are in the reference.
- One m593 frame gets worse, 2.0 s (0.0304 to 0.0327), at the height of the transition.

**Consequences.** A scene that used `composite-original` on a filter or adjusting layer to bring back the picture below
draws only its effects now; lower the layer's `opacity` to mix the picture back in. `composite-original` on a layer with
content of its own is unchanged.

**Rejected.** The adjusting layer's own shape or solid as its original. Both layers are filled white, so `overlay` and
`screen` would give a white frame.

**Not known.** What `copy`, the stencils and the silhouettes do on an adjusting layer. No corpus sample has one there;
they follow from the empty original.
