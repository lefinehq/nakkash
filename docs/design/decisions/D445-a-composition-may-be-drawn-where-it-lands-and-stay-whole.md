### D445. A composition may be drawn where it lands and stay whole

- **Decision:** `"continuous": true` on a `comp` layer draws its composition at the size it lands at, however large, and still by itself: cut to its canvas, with its background, its layers blending among themselves. The Lottie import writes it on every composition.
- **Why:**
  - Without a switch a composition that lands magnified is drawn on its own px and resampled ([D122](D122-an-uncollapsed-composition-is-drawn-on-its-own-px-and.md)), which is what `.aep` files need. A Lottie player never leaves outlines, so there a drawing of 48 px shown at 2,000 % is sharp.
  - `collapse` is sharp too, but its layers join the canvas around them: they are not cut and they blend with what is below.
  - Vector footage has the same key for the same thing ([D70](D070-vector-footage-is-drawn-from-its-outlines.md)).
- **Not chosen:** drawing every composition where it lands. The corpus was measured both ways and is closer resampled.
