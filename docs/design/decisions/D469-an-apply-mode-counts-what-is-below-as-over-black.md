### D469. An apply mode counts what is below as over black

- **Context:** the blend modes here follow the usual sum for pictures with an alpha: where nothing is below, the picture on top shows as it is. Merges in a composition of nodes give something else there, black for `Multiply`, and a title that dodges a noise over a text filled the frame with noise.
- **Decision:** the import blends over what is below laid on black, and gives the result the alpha the two pictures have together. `Color Dodge` and `Difference` lay the picture on top on black as well, and `Color Burn` lays it on white, each the colour that changes nothing in its mode. `Screen` and `Exclusion` give the same either way, `LinearBurn`, `DarkerColor` and `LighterColor` do follow the usual sum, and where the import can tell that what is below is opaque it adds nothing.
- **Also:** the layers of a `MultiMerge` have their own apply mode and share, which were not read.
- **Measured:** 19 modes of a `Merge` and of a `MultiMerge`, each with four pairs of alphas, over ramps of both colours, match these sums to 1e-5, and so do their alphas and a share below 1.
- **Limits:** `Hue`, `Saturation`, `Color` and `Luminosity` measure how bright a colour is in another way than the modes here, by up to 0.4 of a colour, and the import says so.
