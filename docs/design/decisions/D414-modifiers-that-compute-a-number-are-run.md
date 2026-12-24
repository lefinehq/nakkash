### D414. Modifiers that compute a number are run

- **Decision:** an input of a `.comp` that is wired to a `LUTLookup` or a `Calculation` holds what that modifier computes at each frame, fitted into keys as an expression's values are ([D362](D362-one-line-expressions-of-a-composition-of-nodes-are-evaluated.md)). Expressions read them too, directly or through an input wired to one.
  - A `LUTLookup` leads a number from 0 to 1 along the composition's frames (`Source = "Duration"`), or takes another number as how far it is (`"Custom"`, `Input`). It follows `Curve` and its eases, turned over by `Invert`, then times `Scale`, plus `Offset`.
  - How far it is, `x`, becomes `(x - TimeOffset) * TimeScale`, and stays at 0 before and at 1 after.
  - A `Calculation` adds, subtracts, multiplies or divides its operands, by `Operator` 0 to 3. Each operand is read at `frame * TimeScale + TimeOffset` of its own.
- **Why:** titles are animated by them. Without them each such value stayed at its default, which often left a frame empty.
- **Evidence:**
  - Files set the offset of a second lead to `1 / TimeScale` of the first, to begin where that ends, and to `1 - 1 / TimeScale`, to end with the composition. Both need the form above.
  - A script in a file at hand works out `TimeScale` and `TimeOffset` for a given first frame and number of frames. Its sums come out only if the frame `n` of `N` is at `n / N`, so the last frame is not yet at 1.
  - Files use `Operator = 2` for a factor and `3` to divide a turn into parts. The application's published manual lists add and subtract before those.
- **What the file does not say**, and is ours: with both eases, each has half of the way; the eases have the usual curves of their names.
- **Not run, and named:** a curve drawn by hand, a `LUTLookup` that states no `Source` or follows a transition, an ease or an operation of another name, and every other kind of modifier.
