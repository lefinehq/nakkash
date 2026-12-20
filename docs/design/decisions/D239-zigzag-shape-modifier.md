### D239. A `zigzag` shape modifier displaces segments into alternating ridges along arc length

**Status:** accepted, 2026-12-19.

**Context.** Corpus projects (`m562`, `m574`, `m779`) use the Zigzag shape modifier (`ADBE Vector Filter - Zigzag`) to turn straight or curved vector segments into regular wavy or sawtooth strokes before subsequent modifiers such as `trim`. Each segment carries a ridge amplitude (`size`, default `10` px), an interior ridge count per segment (`ridges`, default `10`), and a join style (`points`: `corner` or `smooth`, default `corner`).

**Decision.** Add a `zigzag` shape modifier to `nakkash-format` (`SHAPES` registry, primary property `size` default `10`, property `ridges` default `10`, setting `points` in `corner | smooth` default `corner`), evaluate it in `nakkash-scene` as a modifier in `MODIFIERS` in list order, and map `ADBE Vector Filter - Zigzag` (`Size`, `Detail`, `Points`) in `nakkash-import` with matching host defaults.

For each subpath segment, divide its arc length into `steps = ridges.round() + 1` equal intervals using arc-length inverse evaluation (`arclen` / `inv_arclen`) so straight cubic Beziers with zero handles space ridges uniformly rather than bunching near endpoints. Displace each sample along the segment's left normal by alternating `+size` and `-size`, connecting adjacent samples with straight lines for `corner` or cubic curves with tangent handles of half a step length (`step_len * 0.5`) for `smooth`.

**Why.** Equal arc-length spacing is required because imported vector paths frequently store straight segments as zero-handle cubic Beziers whose parametric speed peaks at `1.5×` in the middle; sampling in parameter `t` stretches central ridges by 50%. Matching the host default `ridges = 10` preserves omitted-default segments (as in `m562`'s `e7`), while alternating normal displacement with half-step tangent handles reproduces both smooth and corner profiles cleanly.

**What is verified and what is derived.** Verified by unit tests in `nakkash-scene` (corner line, smooth closed subpath, arc-length spacing on zero-handle cubics) and `nakkash-import` (`zigzag_modifier_maps_size_ridges_and_points`), and measured against `m562`, `m574`, `m779` + 10 canaries: `ADBE Vector Filter - Zigzag` unsupported drops to `0` across all three samples, `m562` frame 6 PSNR improves `39.15 dB → 42.27 dB` (`e7` crop MAE `0.0212 → 0.0103`, `e11` crop MAE `0.0372 → 0.0132`), and zero scored `content_error` regressions occur.
