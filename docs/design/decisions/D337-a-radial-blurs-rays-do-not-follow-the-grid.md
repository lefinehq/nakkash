### D337. A radial blur's rays do not follow the grid

**Status:** accepted, 2026-12-23.

**Context.** `radial-blur` (`zoom`) and `radial-fast-blur`
([D203](D203-radial-fast-blur-carries-pixels-outward-along-rays-with-exponential-decay.md)) read the layer along rays out
from their centre and mix each pixel from the two rays either side of it. The rays were laid one px apart at the grid's
farthest corner, so how many there were, and where a centre outside the grid had its first one, followed from where the
centre lay on the grid. Moving a layer and its centre by a few whole px drew it off other rays, and sharp edges changed
with it. The fuzz relation `translate` ([D103](D103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and.md)) found
it on `radial-fast-blur`: a 98x199 box moved 3 px across and 2 down changed by up to 10 levels. `radial-blur` had the
same fault: 10 levels at 1 %, 4 at 20 %. A spin's rings are one px apart from the centre and never had it.

**Decision.** The rays part a whole turn into a power of two, the first that leaves them at most one px apart at the
grid's farthest corner, counted from the x axis. A centre outside the grid reads the part of the same rays that the grid
spans. This is in `Rays::of`, which both effects and the GPU path share.

**Rejected.** Reading only what is carried off the rays and leaving each pixel's own colour as it is. It keeps a faint
`radial-fast-blur` sharper, but still left 6 levels between the two positions, and it did not measure better (m563 and
m827 rose by 0.00001 or less).

**Consequences.** A move that takes the farthest corner past the next power of two still changes the rays, once per
doubling of that distance. Up to twice as many rays are read: a `radial-blur` on a 3840x2160 frame went from 0.63 to
0.81 s for the whole render. Measured on the seven corpus samples that use either effect, and the canaries: no content
error moves by more than 0.000001.
