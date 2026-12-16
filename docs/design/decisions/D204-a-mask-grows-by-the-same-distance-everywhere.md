### D204. A mask grows by the same distance everywhere

**Status:** accepted, 2026-12-16.

**Context.** A mask's `expand` moved its edge out or in ([D55](D055-masks-are-items-that-cut-a-layer-content-before-its-effects.md)). The rasteriser did it after filling the outline: each pixel took the largest coverage within a square of the expansion's radius, one axis at a time. A square grows a corner by the expansion along x and along y at once, so a point on a diagonal moved √2 times as far as one on a side. An ellipse grew into a rounded box. For the small expansions of most masks that is hard to see. For large ones it is the whole shape.

m769's glow spot is a circle of radius 160 expanded by 500 and feathered by 700: we drew a 1320 px rounded square of light where the reference draws a round one. m773's background lattice sits under a subtracted ellipse (radii 603 by 712) expanded by 409 and feathered by 535: the hole it cuts grew into a box past every corner of the frame, so none of the lattice showed. The reference shows it at the frame's edges, fading in towards the middle.

**Decision.** A mask that grows moves its outline itself before it is filled: every closed subpath is offset outward by the expansion, by the same distance at every point, whichever way it runs (`grow_outward` in `nakkash-scene`, with the path offset shape `expand` items use and round joins, so corners round about themselves). The rasteriser then grows it by nothing. A mask that shrinks is still shrunk by the rasteriser, as before.

**Why.** The original's expansion moves the mask's edge a set distance outward, so a grown ellipse is a larger rounded outline and a grown rectangle has rounded corners. The outline offset gives exactly that, with anti-aliased edges, on the CPU and the GPU alike, because both fill the grown outline. Offsetting a path outward cannot fold over itself, so it is safe for any size.

**What is verified and what is derived.** Verified by the unit test `a_mask_grows_outward_by_the_same_distance_whichever_way_it_runs`: a circle grown by 30 is a circle of radius 80 whichever way it runs, the corners of its box stay uncovered, and a grown rectangle's corners are rounded. The masks golden and the `v1/masks` compat snapshot change at the corners of the rectangle expanded by 6. Derived from the corpus: m769 all 0.0366 → 0.0152. With D205, m773's lattice amplitude per 80 px column along rows 40, 540 and 1040 follows the reference's (row 540: ours 30 14 7 2 against 37 20 13 6 from the left edge).

**Consequences.** Grown masks keep their shape. Only m769 and m773 in the corpus grow a mask. Measured together with D205 on them, the 25 `motion-tile` samples and the canaries against a copy of the ledger: no content error is worse; m769 all 0.0366 → 0.0152 (settled 0.0107). The only `worse:` lines are failing shares: m563 settled +0.0002, as in D197–D201, and the excluded m578 and m580.

**Not now.** Shrinking. An inward offset can fold where it passes a curve's radius, which needs its loops cut away; the square erosion stays for negative `expand` until a sample needs it. No scored sample shrinks a mask.
