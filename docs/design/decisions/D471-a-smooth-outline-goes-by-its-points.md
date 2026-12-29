### D471. A smooth outline goes by its points

- **Context:** `sBSpline` draws a closed outline that its points pull without lying on it. Such an outline was left out.
- **Decision:** the import reads a closed one of the fourth order as the uniform cubic B-spline it is, written as Béziers: from each point's own place it goes a sixth of the way to each of the two beside it, and its handles lie a third of the way along the lines between the points.
- **Measured:** the cloud of a title, nine such outlines, is within 5 of 255 levels.
- **Limits:** open ones and those of another order are named and left out.
