### D450. A shape property keeps its number

- **Decision:** to an expression, a property of a shape has the number the original gives it, whether or not the project stores the properties before it: the outer radius of a star is always its seventh. The numbers cover paths, rectangles, ellipses, stars, fills, strokes, their gradients, trims, and the transforms of groups and repeaters.
- **Why:** a project leaves out properties at their default, and rigs read properties by number. Numbered as stored, the seventh property of a star was its inner roundness or nothing, and a limb stood in the wrong place.
- **Evidence:** a Lottie file writes the number beside each property (`ix`). Over the 500 test files each property has one number, but for a few files that write 2 beside every one.
- **Not chosen:** taking the number from the file. A project does not hold it, and the two would then need two ways.
