### D308. `supersample` leaves out `find-edges`

**Status:** accepted, 2026-12-21.

**Context.** The fuzz relation `supersample` holds a scene drawn at twice its size and averaged over 2 × 2 blocks within a mean of 0.5 levels and 1 % of px past 32 levels ([D103](D103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and.md)). It already leaves out the effects of `transform::ON_THE_GRID`, which draw on the grid of px they run on (`bevel`, `polar-coordinates`). Repro `8bc9366709b1` from the campaign at `05cd3e9c` is a letter `Ş` on 25x150 px under `find-edges` (dark on light). It still breaks the rule on the tip: a mean of 4.79 levels and 5.2 % of px past 32, the largest 139.

`find-edges` takes each colour channel's slope by the Sobel operator over the 3x3 px around each px. Its lines are a px or two of the grid wide, whatever the layer's size. Twice the px draw a line half as wide, and the 2 × 2 average makes it half as dark. Unlike `bevel` and `polar-coordinates`, this does not fade as the layer grows. Measured on the same letter scaled up: 4 times larger, a mean of 1.34 and 1.4 % past; 10 times larger, 0.69 and 0.71 % past (light on dark: 0.71 and 0.73 %). The letter without the effect is 0.22 and 0.18 %.

**Decision.** `find-edges` joins `transform::ON_THE_GRID`, so `supersample` leaves out a scene that holds it. The effect does not change.

**Why.** After Effects' Find Edges also works on the layer's px: a layer drawn at twice its size gets lines one px of the larger grid wide. Widening the kernel with the layer's scale would draw what neither program draws. The rule cannot be loosened for it either: the error is a share of the edges, not of rounding, so no bound holds at every size.

**Consequences.** Rendering does not change, so the corpus does not change. `supersample` no longer compares scenes with `find-edges`; the other relations (`translate`, `precomp`, `quality`, …) still check them. The repro is fuzz case `relation-supersample-8bc9366709b1` with status `fixed`. Without the change it replays as open.
