### D447. A gradient may mix colour and opacity apart

- **Decision:** `gradient-fill` and `gradient-stroke` take `mix`. `premultiplied`, the default, weighs the colour of a stop by how opaque it is. `straight` mixes colour and opacity each on its own. An import writes `straight` where the stops of a gradient are not equally opaque.
- **Why:** the two differ wherever stops are not equally opaque. From opaque red to clear blue, `premultiplied` stays red as it fades and `straight` turns purple on the way. The Lottie player fades a gradient by a second one, which is the straight mix, and layered projects draw the same ([D452](D452-what-the-originals-own-frames-of-small-projects-settle.md)).
- **Measured** on one row of a gradient with five colours and five opacities, against the player: straight colours with stops at whole percents are at most 0.98 levels off, premultiplied ones 16.3.
- **Not chosen:**
  - More stops along the way that follow the straight mix. A palette slot would then hold colours nobody chose, and a moved stop would leave them behind.
  - Changing the mix for every gradient. Scenes made with the present one would change, and it is the better default for a fade: a clear stop's colour is one nobody sees.
