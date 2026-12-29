### D478. A filled shape has a border too

- **Decision:** a filled shape of a composition of nodes that states a `BorderWidth` is larger by half of it on each side, as one that is only a border is. `JoinStyle` says the shape of its corners: 0 cuts them, 1 rounds them, as by default, and 2 and 3 draw them out to a point. What grows the shape further comes after it.
- **Why:** it was named as left out, on the belief that a border says nothing of a filled shape.
- **Evidence:** a rectangle, an ellipse, a star and a shape of five sides with and without a border of 0.04, in the original's own frames: each reaches 38 px further on each side, half of 0.04 of the width. The star with each of the four joins has the corners named here, and 2 and 3 are the same picture.
