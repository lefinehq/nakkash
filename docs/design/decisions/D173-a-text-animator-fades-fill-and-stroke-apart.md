### D173. A text animator fades a part's fill and stroke apart from each other

**Status:** accepted, 2026-12-15.

**Context.** A text animator could fade a whole part (`opacity`) and turn its fill or stroke colour, but not fade one ink alone. Imported titles that draw outlined text fade the fill away and keep the stroke (or the other way round) with the animator properties *Fill Opacity* and *Stroke Opacity*; the import reported both unsupported and drew the fill at full strength.

**Decision.**

- An animator has two more properties, `fill-opacity` and `stroke-opacity`, each 0 to 1 and 1 at rest. Like `opacity`, each moves from 1 toward the animator's value by how much the part is chosen, and several animators multiply.
- Each fades only its own ink: the part's `opacity` and the other ink stay as they are.
- The fade is kept apart from the ink's colour while the animators apply and scales the colour's alpha once they all have, so an animator's `fill` or `stroke` colour, which carries an alpha of its own, turns the colour but never undoes or redoes a fade, in whatever order the animators come.
- The import maps `ADBE Text Fill Opacity` and `ADBE Text Stroke Opacity` (percent) to them.

**Why.** The original keeps an ink's colour and opacity as separate properties of the part. Folding the fade into the colour's alpha at once would let a later colour animator, whose colour is opaque, cancel it.

**What is verified and what is derived.** Measured on the corpus with `nakkash fidelity`: m617, five titles whose fill fades out from a selector-free animator, goes from 0.1738 to 0.1656 mean content error over all frames (settled 0.2044 → 0.2004), and its unsupported list empties; m839 loses its only unsupported entry with its numbers unchanged. Derived: that several animators' fades multiply as `opacity`'s do, and that a negative choice cannot overshoot (the fade is clamped to 0 to 1).

**Consequences.** Scenes that do not set the two properties draw as before. A part whose fill fades to nothing still draws its stroke.
