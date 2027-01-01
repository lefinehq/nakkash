### D528. A dash round a whole outline leaves it whole

- **Decision:** a dash that covers the whole of a closed outline draws that outline, closed, as it is drawn without dashes: no caps and no cut where it begins.
- **Why:** kurbo's dashes give the last segment of such an outline after the element that closes it. A circle whose dash is longer than its way round was closed by a straight line across its last quarter, and that quarter was drawn again as a spike from the circle's start. A trimmed path that animates to its whole length, and a pattern scaled past a small shape, both pass through this.
- **Where:** a crate of its own, `nakkash-stroke`, cuts dashes and strokes for the rasteriser, the PostScript interpreter and the vector files. The lints refuse kurbo's own functions anywhere else, so a new caller cannot bring the fault back.
- **What does not change:** where the pattern breaks an outline, its dashes and its stroke are kurbo's, bit for bit.
- **Rejected:** carrying a changed kurbo, which a published crate cannot do without publishing it under another name; and putting the order right in each of the seven callers.
- **Verified** by unit tests of circles, several outlines and an outline closed by a line, for every cap, and by a property test that compares broken outlines with kurbo's.
