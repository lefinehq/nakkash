### D200. Four-colour points meet in soft spots

**Status:** accepted, 2026-12-16.

**Context.** `four-color` weighed its four colours by the inverse of each pixel's distance to their points, to the power 2 × 100 / `blend`. The weight of a point grew without bound as a pixel neared it, so every point drew a sharp spot of its own colour. m559's background is a full-frame layer and a rotated diamond, each with a four-colour gradient of two colours (violet and red) at four points, under a 6 % noise. Against the reference, the diamond's spots were brighter and tighter than the reference's (all content error 0.0135 after [D198](D198-noise-spreads-its-amount-across-both-sides.md)).

**Decision.** The weight of a point is (d² + 100²)^(−100 / `blend`) for a pixel d px from it in the layer: the squared distance gains a fixed 100² px² before the power. At `blend` 100 that is 1 / (d² + 100²). Far from the points this is the old falloff; within about 100 px of a point the weight levels off, so the colours meet in round spots. The power still comes from `blend` alone. CPU and GPU draw it the same way: the GPU kernel takes the added square in `k.z`.

**Why.** On m559's frame f0008 (3.50 s, settled), each reference pixel's share of violet was read along the blue-minus-red axis. That share was compared with the weights the scene's points give, over a 4 px grid inside the stroke frame, separately for the outer layer and for the diamond:

| weights | outer layer, mean \|Δ share\| | diamond |
| --- | --- | --- |
| d^−p, p = 2 (before) | 0.0108 | 0.0420 |
| d^−p, best p = 1.75 | 0.0137 | 0.0297 |
| (d² + 50²)^−1 | 0.0087 | 0.0347 |
| (d² + 100²)^−1 (this decision) | 0.0041 | 0.0189 |
| (d² + 150²)^−1 | 0.0104 | 0.0370 |
| (d² + 100²)^−0.95 or ^−1.05, best softness | 0.0064–0.0075 | 0.0204–0.0208 |

No power without the added square fits both regions. The added square fits both, and its best value, 100 px, is the same in both. The points are taken in the space the layer draws in (the diamond is collapsed, so in the comp's px). Mapping them through the diamond's rotation and scale instead fits far worse (0.20–0.25).

Two readings of `blend` agree at its default of 100. In the first, the square added is `blend`² and the power stays −1. In the second (this decision), the square is fixed at 100² and `blend` sets the power as before. The only corpus sample with another `blend` is m613, where it is 500 on 22 layers. The first reading makes m613 worse (all 0.2288 → 0.2295, settled 0.2259 → 0.2268); this decision makes it slightly better (0.2287, 0.2256).

**What is verified and what is derived.** Verified by the unit tests `a_point_holds_its_colour_only_as_far_as_the_softened_distances_say` (a pixel on a point, at `blend` 100 and 50, gets the closed-form weights) and `four_colors_mix_between_their_points`, and by the GPU parity tests for every operation and `blend`. Measured: the table above, on m559 only. Derived: that the 100 px is fixed in px of the layer rather than scaled with the layer's size (every corpus layer that uses it is 1920 × 1080 or drawn in a 1920 × 1080 comp). Also derived: how `blend` and the softness combine away from 100, where only m613's small gain supports this reading.

**Consequences.** Four-colour gradients are smoother near their points; far from them nothing changes. Against the ledger, on the 11 samples whose scenes use `four-color`: m559 all 0.0135 → 0.0110 (settled 0.0129 → 0.0107); m613 0.2288 → 0.2287; m819 and m831 better by 0.0001. The rest are unchanged, and no canary gets worse.
