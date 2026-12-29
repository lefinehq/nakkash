### D472. The most within a disc

- **Context:** `minimax` takes the most or the least within a box, so what it grows gets square corners. The filter a composition of nodes calls circular grows round ones.
- **Decision:** `minimax` has a setting, `window`: `box`, the default, or `disc`. A disc is taken row by row, each as wide as the disc is there, with the px at its ends weighed by how much of them it covers.
- **Measured:** an erosion of 62 px of a noise is within 1.1 of 255 levels of the original's on average.
