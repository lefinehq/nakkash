### D290. Spotlight cone lighting effect (`CC Spotlight`)

**Context.** Projects using `CC Spotlight` project a directional 3D cone light onto a 2D layer from an elevated source `(from, height)` aimed at `to`, with configurable cone angle, edge softness, colour, intensity, and render mode.

**Decision.** Add the `spotlight` effect with `from`, `to`, `height`, `cone-angle`, `edge-softness`, `color`, `intensity`, and `render` (`light-shadow`, `light-only`, `light-add`, `light-add-plus`). Evaluate the 3D cone incidence and smoothstep edge attenuation per pixel and map `CC Spotlight` onto it.

**Consequences.** Spotlight-lit logos and titles import cleanly without unsupported items.
