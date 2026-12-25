### D415. A mask of a composition of nodes is a picture too

- **Decision:** a mask tool of a `.comp` that is wired where a tool takes a picture, into a `Transform`, a `Merge` or another that moves, joins or shows it, is a white picture cut to that mask, as large as the mask says it is. What comes of it can be a mask again, by its alpha.
  - A `TriangleMask` is a mask as the others are, from its three corners, which may move. One that leaves a corner out is not drawn as a mask, since no file at hand says where the corner is then; the report names it.
- **Why:** files grow, move and join masks by the tools that do so with pictures. A moved mask was no mask here, so what it should have cut filled the frame.
- **Before:** a mask as a picture drew nothing, and the tool cut by what came of it was drawn whole.
- **Not carried over, and named as before:** masks made of a B-spline, whose points have weights no source at hand explains.
