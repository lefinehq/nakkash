### D329. A layout fix always clears its rule's area

**Status:** accepted, 2026-12-22. Refines [D102](D102-a-fix-line-applies-as-printed-and-clears-its-finding.md).

**Context.** The fuzz campaign reduced `relation-fix-clears-5416ab1a0dc7`: a `150x116` scene (`14f`) with a stroked shape layer `l4` spanning `74..188` across and `57..173` down (`114x116`). The title-safe area is `135x104.4`, so `l4` is taller than the safe area (`116 > 104.4`) without being taller than the canvas (`116 <= 116`). Because shapes may bleed past an area they are larger than on purpose, `l4` bled the safe area (`aim`) on Y while still failing `offscreen` against the canvas (`area`).

In `crates/nakkash-query/src/fix.rs`:
- `axis_shift` tried `[aim, area].into_iter().find_map(range)` and stopped at `aim`'s unconstrained `(-∞, +∞)` range, leaving Y unmoved (`0.0`).
- `hint` tried `[aim, area].into_iter().find_map(|target| pairs().find(|&pair| lands(by(pair), target)))` and accepted `l4 at="29 center"` because it satisfied `aim` (with Y bleeding), even though `offscreen` remained (`+57px`).

**Decision.**
- In `axis_shift`, intersect `range(area)` and `range(aim)` when both exist and overlap; fall back to `range(area)` alone when no move satisfies both. A frame that bleeds `aim` stays constrained by `area` on that axis.
- In `hint`, always require `lands(move_by, area)`; prefer a move that satisfies both `lands(move_by, area)` and `lands(move_by, aim)`, falling back to `lands(move_by, area)` alone.

**Consequences.** Any bleeding shape or image whose size sits between the title-safe area and the canvas now receives a fix that clears `offscreen` instead of leaving it unresolved. On `relation-fix-clears-5416ab1a0dc7`, `check` prints `l4 at="29 1"`, clearing both `offscreen` and `unsafe`. Frames larger than the canvas continue to bleed as before. Rendering is unchanged.

**Rejected.**
- Widening `aim` to ignore bleeding on shapes: `unsafe` still intends shapes larger than the safe area to bleed when they fit inside the canvas.
- Suppressing fix hints whenever a shape's height or width falls between `aim` and `area`: a valid move exists that clears both rules.
