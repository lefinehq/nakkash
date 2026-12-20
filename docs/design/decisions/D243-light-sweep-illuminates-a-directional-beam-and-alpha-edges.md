### D243. `light-sweep` illuminates a directional beam and alpha edges

**Status:** accepted, 2026-12-19.

**Context.** Corpus projects `m594` (`24` occurrences), `m787` (`1`), and `m803` (`1`) apply `CC Light Sweep` to sweep a directional sheen across text, shapes, and logos, highlighting both the surface and alpha silhouette edges.

**Decision.** Add the `light-sweep` effect to `nakkash-format` (`intensity` primary `0..=5` default `0.25`, `center` `[0, 0]` splitting into `center-x`/`center-y`, `direction` default `-30°`, `width` `0..=4000` default `50`, `edge-intensity` `0..=5` default `0.5`, `edge-thickness` `0..=20` default `4`, `color` default `#FFFAF0FF`, settings `shape: sharp | smooth | linear` default `sharp` and `reception: add | composite | cutout` default `add`), implement it in `nakkash-raster`, and map `CC Light Sweep` (`-0001..=-0009`) in `nakkash-import`.

Each pixel maps back to layer coordinates via `space.transform.inverse()`; its perpendicular distance `dist = |(lx - cx) cos θ + (ly - cy) sin θ|` divided by `width` feeds the falloff profile (`(1 - u)^2` for `sharp`, `0.5 (1 + cos πu)` for `smooth`, `1 - u` for `linear`). When `edge-intensity > 0` and `edge-thickness > 0`, a separable box blur of the alpha channel (radius `edge-thickness * 0.5 * px_scale`) yields an interior boundary highlight `((alpha - alpha_blur) * 2).clamp(0, 1)`. Total light `beam * (intensity + edge_intensity * edge)` combines via `add`, `composite`, or `cutout`.

**Why.** Mapping pixel centers back through `space.transform.inverse()` keeps the beam geometry exact under arbitrary layer transforms and cropping. Calibrating the beam half-width to `width` matches the diagonal sheen span across `m803`'s `JHONSON & KAHILL` lettering (`f0011.png`) better than `width * 0.5` (`m803` error drops twice as much).

**What is verified and what is derived.** Verified by unit tests in `nakkash-raster` (`light_sweep_brightens_pixels_along_its_band_and_cutout_isolates_beam`) and `nakkash-import` (`light_sweep_maps_beam_and_edge_parameters`), compatibility scene `light-sweep.json`, and targeted fidelity on `m594`, `m787`, and `m803`: cleared all `26` `CC Light Sweep` unsupported gaps (`24 + 1 + 1 → 0`), improved `m803` (`all 0.028038 → 0.027944`, `settled 0.032225 → 0.032091`, failing `27.98 % → 27.97 %`), with zero `worse:` entries.
