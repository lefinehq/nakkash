### D407. Masks of a composition of nodes move along paths and may be lines

- **Decision:** the masks of [D366](D366-texts-masks-and-colours-of-a-composition-of-nodes.md) carry over more of what their files state:
  - **A path on `Center`** moves the mask along it, by length, as it does a picture. Before, the mask stayed in the middle of the frame. A path between two points is straight, so its keys carry over as they are, one for each side. Any other is followed at every frame, to a hundredth of a px. The `Pivot` of a transform and the ends of a gradient take a path the same way.
  - **An outline whose ends are apart, with a `BorderWidth`,** is a line of that width, whether the file states `Solid` or not. It has no inside to fill.
  - **The paint mode `Invert`** turns the masks before it inside out where the mask is: the difference of the two.
  - **`BorderWidth` of a filled mask** grows it by half the border, or shrinks it where that is below 0.
- **And the report** no longer names what a tool states without using it: the colours a `Background` keeps of a fill it does not have, the ends and corners of a line on a mask that is filled, and how long a still picture is held, which shows all along. A `Loader` of clips shows within its `GlobalIn` and `GlobalOut`.
- **Why:** a mask in the wrong place hides the picture or uncovers another. Thirteen masks in six files at hand go along a path. One was a grey bar in the middle of the frame that belongs behind a name at its foot.
- **Evidence:**
  - **Lines.** Of the 32 outlines at hand with ends apart, 29 state `Solid` 0. Two of the others are written on by `WriteLength`, state how their ends look and are called lines. Filled, they were triangles. The last is one of several masks.
  - **`Invert`** and what a border does to a filled mask, that it thickens or narrows it, are described in the application's published manual. The mode's use at hand cuts a triangle out of a rounded box, over a white disc: a play button.
- **Not confirmed**, and named in the report: that a border grows a filled mask by half its width, as a line of that width reaches past its outline. The manual gives no number.
- **Not read, and named:** a line among several masks, and a path on the `Center` of an `sPolygon`.
