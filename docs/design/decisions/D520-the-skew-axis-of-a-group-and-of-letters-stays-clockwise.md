### D520. The skew axis of a group and of letters stays clockwise

- **Decision:** `skew-axis` of a shape group and of a text animator counts clockwise from across, as the format has said since it had one. A project counts it the other way, and the import writes its opposite ([D452](D452-what-the-originals-own-frames-of-small-projects-settle.md)). The shear of the `transform` effect counts counter-clockwise, as before, and its descriptions say so now.
- **Why:**
  - Two branches found the same error in imports and mended it at two ends: D452 in the import, against the original's lossless frames, and this decision, at first, by turning the renderer's axis round. Merged, the two undid each other, and a leaning group or letter of a project leaned the wrong way again.
  - Turning it in the renderer changes how a scene already written draws. Turning it in the import does not ([D36](D036-the-format-only-changes-in-the-open.md)).
- **Evidence:** at 0 and 90 degrees both senses are the same. `m756` tells them apart, with axes of −234 and 120 degrees: with the axis the right way its content error over the frames that move falls from 0.0916 to 0.0281 and from 0.0807 to 0.0300.
- **Held by:** tests of the slant, of a group and of an animator at 45 and −45 degrees, where the senses differ.
- **Not chosen:** the renderer's axis turned, and the import's as it is stored. Imports would come out the same, and every scene with an axis between 0 and 90 degrees would draw differently.
