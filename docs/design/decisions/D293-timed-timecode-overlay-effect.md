### D293. Timed timecode overlay effect (`ADBE Timecode`)

**Context.** Projects using `ADBE Timecode` draw a formatted SMPTE, frame-number, or film-feet counter driven by the layer's time.

**Decision.** Add the timed `timecode` effect (`timed: true`, listed in `READS_TIME`) with `time-units`, `starting-frame`, `position`, `size`, `color`, `box-color`, `opacity`, `display` (`smpte`, `frames`, `feet-35mm`, `feet-16mm`), `source`, `drop-frame`, `show-box`, and `composite`. Render monospaced 5x7 glyphs scaled to `size` with optional backing box, and map `ADBE Timecode` onto it.

**Consequences.** Timecode overlays advance deterministically with layer time and import without unsupported gaps.
