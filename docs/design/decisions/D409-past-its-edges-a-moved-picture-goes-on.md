### D409. Past its edges, a moved picture goes on

- **Decision:** where a `Transform` or a `Merge` says what lies past the edges of the picture it moves (`Edges`), the picture is a composition of its own, tiled by `motion-tile` ([D205](D205-motion-tile-draws-past-its-layer-box.md)).
  - `Edges = 1` repeats it. `Edges = 3` mirrors it at each joint. `0`, or none stated, leaves nothing there.
  - It is tiled as far as the frame ever shows, which the import finds from the motion itself, and no further. A motion that never leaves the picture adds no tiles.
- **Why:** a transition that slides or turns a picture shows what is past its edges for most of its length. Without it the frame is black there.
- **Evidence:** the application's published manual lists the choices in the order canvas, wrap, duplicate, mirror. That the file counts them from 0 in that order is read from the files at hand: slides that ask for `3` move by two whole widths and end where they started, which only a mirrored row does.
- **Not carried over, and named:** `Edges = 2`, the last row and column of pixels drawn out. No effect here does it to a layer. Nor is a picture tiled more than 25 times across.
