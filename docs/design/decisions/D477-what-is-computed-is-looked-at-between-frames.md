### D477. What is computed is looked at between frames

- **Decision:** a number that a composition of nodes computes is baked from its value at four moments of each frame, and not one, where the composition shows moments between two frames: where a tool is blurred by its motion, or a copy is so much later than what it copies. What is written stays as few keys as come as close to it, and between two moments side by side it bends as it does on both sides of them.
- **Decision:** a curve from 0 to 1 whose handle reaches past the other key of its segment is followed in 256 parts of the segment. It was followed at whole frames, of which such a curve has none, and so went straight.
- **Why:** a copy that is 0.86 of a frame earlier shows a text that slides in by a steep curve, and a straight line between two frames is up to 14 px from it. A text that crosses the frame stood 0.35 of its width from its place.
- **Evidence:** the place of that text in the original's frames 1, 4, 8 and 12 of 16 is what the curve gives with its handles as they are, within 0.0004 of the width.
