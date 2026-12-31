### D451. A `bloat` swells the sides of an outline

- **Decision:** shapes get a modifier `bloat`. It moves every point of an outline `amount` of its way to the middle, and every handle as much of its way away from it. A straight side has its handles at its ends. A negative `amount` puckers: the points move out and the handles in.
  - `amount` is a share, 0 at rest, as the other shares of a scene are.
  - `center` says what the middle is: `box`, the default, is the middle of the box around the points; `mean` is their mean. Each subpath has its own, and the point that closes an outline counts once.
  - The import maps the shape filter of layered projects to it, and the `pb` shape of Lottie files with `mean`.
- **Why:** nothing in a scene gave these curves, and three of the 516 Lottie files measured use them.
- **Evidence:** two small projects of one polygon, bloated by 40 and by −40, each with the original's own frame ([D452](D452-what-the-originals-own-frames-of-small-projects-settle.md)). Over the opacity of that frame, a drawing about the box is 0.0018 and 0.0028 off, one about the mean 0.0051 and 0.0102, and any other amount is worse. The Lottie player takes the mean.
- **Not chosen:** two modifiers, `pucker` and `bloat`. An animation may go from one to the other, which one signed amount can do.
