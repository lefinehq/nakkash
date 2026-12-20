### D281. Particle-world simulates 3D particles projected through a virtual camera

**Status:** Decided.

**Context.** Projects using 3D world-space particle emitters (`CC Particle World`) were previously
left out via `Policy::InPlace` and reported as unsupported, representing the single largest
remaining block of engine-fixable unsupported findings in the corpus.

**Decision.** Add the timed `particle-world` effect (`rate` integrated, `longevity`, 3D producer
position and radii, 3D velocity/gravity/resistance/direction-axis/extra physics, birth/death and
5-stop custom colour maps, 3D tumbling rotation, virtual camera distance/orientation/FOV, random
seed, optional `texture` input layer, and `animation`, `shape`, `color-map`, `opacity-map`, and
`transfer` settings) to `nakkash-format`, `nakkash-raster` (`READS_TIME`), and `nakkash-import`,
removing `CC Particle World` from `Policy::InPlace`. Particles evaluate in closed form from their
birth index and running total of `rate`, project through the virtual camera with back-to-front
depth sorting under `over` transfer, and render lines, stars, spheres, bubbles, lenses, tumbling
triangles/quads, or textured quads sampling the `texture` input layer.

**Consequences.** `CC Particle World` imports without unsupported gaps across all corpus projects
and renders deterministically per frame without inter-frame simulation state.
