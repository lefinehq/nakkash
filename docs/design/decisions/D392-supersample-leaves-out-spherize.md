### D392. `supersample` leaves out `spherize`

**Status:** accepted, 2026-12-24.

**Context.** The fuzz relation `supersample` holds a scene drawn at twice its size and averaged over 2 × 2 blocks within a mean of 0.5 levels and 1 % of px past 32 levels ([D103](D103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and.md)). It already leaves out the effects of `transform::ON_THE_GRID`, which depend on the grid of px they run on (`bevel`, `polar-coordinates`, and `find-edges` per [D308](D308-supersample-leaves-out-find-edges.md)). Repro `5891e6af8026` from the campaign at `82961eb5` is a `245x69 r23` rounded rect on `146x57` px positioned at `[102.26, 69.88]` under `spherize: 2580`. It breaks the rule with a mean of 1.1217 levels and 2.523 % of px past 32 (largest 64).

`Spherize::source` operates in layer coordinates, so its radius and centre scale linearly with the layer transform. Inside the disc (`r << radius`), however, `spherize` resamples the pre-rasterised layer grid off the grid through bilinear interpolation while magnifying its middle by `pi/2` (`~1.57x`). On a 1x grid, a sharp horizontal or rounded edge softens across `~2.57` grid pixels (even an integer-aligned edge differs by ~46 levels on adjacent rows, and subpixel edges by 64–75 levels); at 2x (`collapse: true`, `scale: [2, 2]`), the same resampling softens edges half as much (`~1.28` original px), leaving a 2-pixel band of 39–75-level differences along the edges.

Checks confirm the buffer path (`whole_box`) is not the cause: keeping the rect strictly inside the `146x57` canvas at the same top edge (`144x20`, `y_top = 35.38`) still gives a mean of 1.2067 and 2.605 % past 32 (largest 56), and a centred `100x30` rect with `spherize: 400, center: [50, 15]` gives a mean of 3.6388 and 5.263 % past 32 (largest 71), dropping to 0.2720 / 0.000 % at 4x and 0.0633 / 0.000 % at 10x. Scaling `5891e6af8026` itself up holds the rule cleanly, matching `polar-coordinates` in D103:

- 1x (`146x57`): mean 1.1217, 2.523 % past 32 (largest 64)
- 2x (`292x114`): mean 0.4203, 0.068 % past 32 (largest 68)
- 4x (`584x228`): mean 0.3004, 0.621 % past 32 (largest 76)
- 8x (`1168x456`): mean 0.0819, 0.016 % past 32 (largest 88)
- 10x (`1460x570`): mean 0.0736, 0.014 % past 32 (largest 77)
- `1920x1080` (`1200x400 r40`, `spherize: 3000`): mean 0.0520, 0.005 % past 32 (largest 76)

**Decision.** `spherize` joins `transform::ON_THE_GRID`, so `supersample` leaves out a scene that holds it. The effect does not change.

**Why.** Like `polar-coordinates`, `spherize` resamples an already-rasterised grid off the grid, so edge softening is proportional to the pixel grid size. That only breaks `supersample` when edges make up a large share of a small frame and vanishes as the scene grows. The other resampling distortions stay compared until calibration finds one past the rule (D103).

**Consequences.** Rendering does not change, so the corpus does not change. `supersample` no longer compares scenes with `spherize`; the other relations (`translate`, `precomp`, `quality`, …) still check them. The repro is fuzz case `relation-supersample-5891e6af8026` with status `fixed`. Without the change it replays as open.
