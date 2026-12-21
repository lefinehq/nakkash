### D317. A mask feather fades over its whole width

**Status:** accepted, 2026-12-21.

**Context.** A mask's feather blurs its coverage by a Gaussian ([D55](D055-masks-are-items-that-cut-a-layer-content-before-its-effects.md)) whose standard deviation was 0.3 px per px of feather. That was set without a measurement. A straight edge feathered by `f` then goes from 90 % to 10 % over 0.77 `f`.

m769's glow spot is a circle of radius 160 expanded by 500 and feathered by 700 ([D204](D204-a-mask-grows-by-the-same-distance-everywhere.md)), white over a grey radial ramp. Rendered alone, our ramp layer matches the reference to a level where the spot does not reach. Where it does, the spot's coverage can be read back from the reference: `(reference − ramp) / (1 − ramp)`. Binned by distance from the spot's centre in the layer's own px, the reference's coverage is 0.78 at 325, 0.49 at 575 and 0.09 at 925; ours was 0.90, 0.59 and 0.08. The right half of the frame was up to 7 levels too bright, and 23 % of its pixels failed.

**Decision.** `SIGMA_PER_FEATHER` is 0.37: a straight edge feathered by `f` fades from 90 % to 10 % over 0.95 `f`, half inside the outline and half outside. Nothing else changes: the feather is still a Gaussian blur of the grown outline, scaled by the layer's scale on each axis, on the CPU and the GPU alike (both take the step's sigma).

**Why.** A 2D Gaussian blur of the grown disc reproduces our own render exactly at 0.3 (mean squared error 2·10⁻⁵ over 320 points), so the model is right and only its width is off. Fitted to the reference over the same 320 points, the error is 0.0067 at 0.3 and 0.0034 at 0.37 with the radius held at 660; the fit is better still at a radius of 620 (0.0018 at 0.37), so part of what is left may be the shape of the original's kernel, which this does not try to match. The feather is the width the edge fades over, which is what 0.37 gives.

**What is verified and what is derived.** Verified by the unit test `a_feathered_edge_fades_from_90_to_10_percent_over_its_feather`. Derived from the corpus, measuring every sample whose scene has a feathered mask (m549, m561, m563, m591, m594, m614, m615, m618, m769, m773, m835, m836) at 0.30, 0.33, 0.35, 0.37 and 0.40:

| sample | 0.30 all / failing | 0.37 all / failing |
| --- | --- | --- |
| m769 | 0.0152 / 23.46 % | 0.0143 / 6.95 % (settled 0.0107 → 0.0097, 21.10 % → 2.73 %) |
| m773 | 0.0135 / 19.58 % | 0.0133 / 18.64 % |
| m591 (excluded) | settled 0.0620 | 0.0618 |
| m549 (excluded) | 0.2015 | 0.2013 |
| m594 | 0.0386 | 0.0387 (ledger 0.0448) |

The others do not change. m594 prefers a narrower feather (0.0386 at 0.33, 0.0389 at 0.40); m769's failing share is lowest at 0.37 and its error at 0.40.

**Consequences.** Every feathered mask fades over a wider band, by a quarter. Golden frames with a feathered mask are drawn again.
