### D288. Remove-color-matting effect (`ADBE Remove Color Matting`)

**Context.** Semi-transparent layers previously composited over a solid matte colour (or given alpha via `channel-combiner` `max-rgb` -> `alpha`) retain a background colour fringe unless un-premultiplied via `ADBE Remove Color Matting`.

**Decision.** Add the `remove-color-matting` effect with `background` (colour) and `clipping` (`on`, `off`), computing `straight_out = (straight - background * (1 - alpha)) / alpha` (clamped to `[0, 1]` when `clipping` is `on`) and re-premultiplying by `alpha`. Map `ADBE Remove Color Matting` onto it.

**Consequences.** Unmult chains (`channel-combiner` followed by `remove-color-matting`) recover full-saturation semi-transparent RGB without dark fringes.
