### D436. An imported point does not leave its path

- **Decision:** where a point moves along a motion path, the import writes each side of its curve with a reach no longer than its speed takes to cover the whole path. `speed(0,0.54,5634,1)` over 1,093 px in 0.367 s becomes `speed(0,0.54,5634,0.5286)`. A value that isn't a point, such as a rotation or an opacity, keeps its reach and may pass its keys.
- **Why:** the original doesn't let a point go past either end of its path. In `m544` three panels rise under such a curve and a fourth under one over 0.267 s. The places they have reached on frame 5 fit the cut reach within 0.0005 of the way at all four. With the whole reach the first of them would still be backing away, 0.18 of the way below its start, and the others are 7 to 9 px off (evidence `SP1`).
- **Why in the import:** a scene's `speed` keeps meaning what it says, and a curve written by hand may still carry a point past its keys.
