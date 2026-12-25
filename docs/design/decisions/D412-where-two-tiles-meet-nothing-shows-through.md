### D412. Where two tiles meet, nothing shows through

**Context.** `motion-tile` reads the layer's drawing at the point each px of a tile stands for. A box that moves by parts of a px ends inside a px of the grid, which the drawing then covers in part. Where two tiles met there, that share was missing on both sides, and what lay below showed as a thin line. On a slide at full size the line was up to a sixth darker than the picture, in a preview at a quarter of the size up to three quarters.

**Decision.** Where two tiles meet, a tile reads no nearer to the edge of the box than the centre of the last px the box fills (`TileJoints`). Where the tiles end, the edge of the box is their edge and is read as before, so it stays soft. A box that lies slanted on the grid is read as before too: one that leaves the canvas is drawn on a buffer along its own sides.

**Why.** A joint is inside the picture. How the box falls on the px of the grid must not show in it.

**What is derived.** Nothing here was measured against an original. The px read in place of the one cut in part is at most one and a half px away.

**Verified** by the raster test `nothing_shows_through_where_two_tiles_meet` and by the parity tests of the GPU, whose kernel reads the same joints.

**Consequences.** A tile of the box's own size on whole px draws bit for bit as before.
