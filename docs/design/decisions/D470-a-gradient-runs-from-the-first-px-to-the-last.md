### D470. A gradient runs from the first px to the last

- **Context:** the import ran the gradient of a `Background` from one edge of the picture to the other. A title that repeats a gradient every 7.68 px showed it: across the frame the pattern slipped by a px.
- **Decision:** a place of 0 is the middle of the first px and a place of 1 that of the last, so a gradient is measured on one px less than the picture has, both ways.
- **Measured:** ramps across and down at 16 bits agree to 1e-5; the period of the repeated gradient is 7.676 px, which is 0.004 of 1919.
