### D476. Two sizes of a move, and an edge drawn out

- **Decision:** `motion-tile` has a third choice for its `edges`: with `hold` there is one tile, and past it lies its outermost px, drawn out to the edge of the output. A move of a composition of nodes whose `Edges` is 2 imports as that, where it was the picture again, mirrored.
- **Decision:** a move whose `UseSizeAndAspect` is off is `XSize` wide. It is `YSize` high where the file states that, and else as high as `Size` says, which was left out before.
- **Why:** a half-tone of two ramps, one turned a quarter about the middle, needs the turned one to go on past its edge: mirrored, it shows a second pattern there.
- **Evidence:** a move with `Size` 0.981 and `XSize` 0.98 is 0.98000 as wide and 0.98099 as high in the original's own frame. The turned ramp of the half-tone is constant from its edge on.
