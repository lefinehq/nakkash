### D487. Only an ease stops at its ends

- **Decision:** a number that a composition of nodes leads along a curve goes on past the curve's ends where the curve is `Linear`, the default, or drawn by hand (`Custom`): in a straight line, as steep as the curve is at that end. Along an ease (`Easing`) it stays at 0 before its start and at 1 after its end, as every number did before ([D455](D455-what-the-originals-own-frames-of-a-drp-settle.md)).
- **Why:** measured on the original in nine cases, by the composition's duration and by a number of its own, forwards and inverted. With a time scale of 4 a `Linear` one is at 3.2 where ours stayed at 1.
