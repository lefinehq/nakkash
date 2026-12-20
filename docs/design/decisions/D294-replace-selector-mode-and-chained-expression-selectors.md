### D294. Replace selector mode and chained expression selectors

**Context.** Text animators in imported projects often place an expression selector after a default full-range selector (`ADBE Text Selector`), replacing the prior selection with the expression's output (without reading a varying `selectorValue`). Previously, `parts::count` rejected any expression selector that was not first in `ADBE Text Selectors`, and `parts` selectors had no `replace` combine mode to overwrite preceding selectors.

**Decision.** Add `"replace"` to the `mode` choices of `parts` selectors (`*a = v` in `nakkash-scene`), and allow `parts::count` to bake an expression selector following earlier visible selectors whenever the expression does not reference `selectorValue` or every preceding visible selector is a static full-range default (`selectorValue == [100, 100, 100]`), emitting `"mode": "replace"` on the resulting `parts` selector. Expressions that read `selectorValue` after non-default selectors continue to report an unsupported diagnostic.

**Consequences.** Chained expression selectors that replace a default range selector (such as bounce/overshoot text rigs) now bake and render cleanly without unsupported gaps.
