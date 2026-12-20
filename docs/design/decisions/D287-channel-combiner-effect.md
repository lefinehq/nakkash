### D287. Channel-combiner effect (`ADBE Channel Combiner`)

**Context.** Projects commonly isolate fire, smoke, or particle layers rendered on black by copying `Max RGB` or `Luminance` into `Alpha` via `ADBE Channel Combiner`, or converting colour spaces (RGB/HLS/YUV).

**Decision.** Add the `channel-combiner` effect with `from` (colour-space conversions and scalar channel/level extractors including `max-rgb`, `min-rgb`, `luminance`, `hue`, `lightness`, `saturation`), `to` (target channel or `*-only`), `inverted`, and `solid-alpha`, and map `ADBE Channel Combiner` onto it.

**Consequences.** Projects using `ADBE Channel Combiner` (including the classic `max-rgb` -> `alpha` unmult chain) import cleanly and evaluate pixel-accurately.
