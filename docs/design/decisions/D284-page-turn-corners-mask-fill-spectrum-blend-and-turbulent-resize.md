### D284. Corner page-turn controls, mask-all fill, spectrum overlap blending, and turbulent-displace resize

**Context.** Four existing effects lacked a single setting used by corpus projects: `page-turn` only supported classic fold-direction controls (dropping corner-fold projects), `fill` did not support filling the union of all layer masks (`ADBE Fill-0007`), `audio-spectrum` did not support blending overlapping band colours (`ADBE AudSpect-0016`), and `turbulent-displace` did not expose a `resize` setting (`ADBE Turbulent Displace-0013`).

**Decision.** Add four backwards-compatible settings whose defaults preserve all existing scenes:
- `page-turn`: `controls` (`classic`, `top-left`, `top-right`, `bottom-left`, `bottom-right`). In corner modes, the fold line bisects the chosen box corner and `position`, facing from the corner towards `position`.
- `fill`: `masks` (`off`, `all`). When `all`, the engine provides the combined mask outline in `Space.outline` and the CPU pixel path rasterises that mask union as the fill coverage (or its complement when `inverted` is `on`).
- `audio-spectrum`: `blend-overlapping` (`off`, `on`). When `on`, `Pen` screen-blends overlapping band strokes instead of overwriting with source-over.
- `turbulent-displace`: `resize` (`off`, `on`), recording whether displaced pixels may extend past the layer's original box.

**Consequences.** Existing scenes keep identical defaults and renders; imported projects using these four options now map cleanly without unsupported gaps.
