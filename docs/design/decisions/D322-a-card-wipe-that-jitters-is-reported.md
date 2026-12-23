### D322. A card wipe that jitters is reported

**Status:** accepted, 2026-12-21.

**Context.** Card Wipe's Position Jitter (X, Y and Z jitter amount) and Rotation Jitter (X, Y and Z
rotation jitter amount) move each card by a random wobble while the wipe runs. The `card-wipe`
effect ([D270](D270-card-wipe-flips-a-grid-of-cards-in-sequence.md),
[D298](D298-card-wipe-3d-camera-distance-and-rotation.md)) does not draw them, and the import
ignored all twelve jitter rows whatever their value. A project that jitters its cards therefore
imported as fully supported while its cards stayed in their grid. In the corpus, m816's photo
cards set Z jitter amount 15 (an expression runs it from 20 down to 0 over the transition) and its
reference shows the cards scattered in depth, and m616 sets X and Y jitter; both read
`unsupported 0`.

**Decision.** The six jitter *amount* rows map to `OnlyDefault`: at their definition's default (0,
no jitter) they stay quiet, otherwise the card wipe is reported as `card <axis> jitter amount` or
`card <axis> rotation jitter amount`. The six jitter *speed* rows stay ignored, since a speed
without an amount moves nothing.

**Why.** The jitter is random per card, so it cannot be matched card by card against a reference,
and drawing it is a feature of its own. Until it is drawn, the report has to say what is missing
rather than score such samples as if nothing were.

**Consequences.** Drawing is unchanged (m563, m609, m616 and m816 keep their content error to four
decimals). m616 now reports 10 unsupported rows and m816 6 (its three Z jitter amounts, plus the
expressions on them that the scene keeps as values).
