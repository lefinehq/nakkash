### D279. Beam supports optional 3D perspective interpolation

**Status:** Decided.

**Context.** The `beam` effect previously interpolated both endpoint positions and beam thickness
linearly from `start` to `end`, and imported the 3D perspective toggle as `OnlyDefault` (reporting
an unsupported gap whenever a project disabled 3D perspective).

**Decision.** Add a `perspective` setting (`off` | `on`, default `off`) to `beam` in both
`nakkash-format` and `nakkash-raster`, and map the project's 3D perspective toggle (`ADBE Laser-0010`)
to it. When `perspective` is `on` and `start-thickness` differs from `end-thickness` (both positive),
`beam_plan` interpolates position and thickness projectively (`u(k) = k * from / ((1 - k) * to + k * from)`,
`w(k) = (from * to) / ((1 - k) * to + k * from)`), which feeds directly into `Plan::Beam` for both
CPU and GPU paths. When `perspective` is `off` (or endpoints share equal thickness), interpolation
stays linear.

**Consequences.** Projects disabling or enabling 3D perspective on beam effects import cleanly
without unsupported findings, and existing scenes remain bit-identical.
