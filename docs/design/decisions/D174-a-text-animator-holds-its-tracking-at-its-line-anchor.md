### D174. A text animator holds its tracking at its line anchor

**Status:** accepted, 2026-12-15.

**Context.** An animator's `tracking` widens a line, and the line kept its paragraph's alignment over the growth: a centred line grew from its middle, a left-aligned one from its start. Imported titles set the animator property *Line Anchor*, which says where on the line that growth is held still whatever the alignment; the import reported it unsupported (three corpus samples) and grew the line from its alignment.

**Decision.**

- An animator has one more property, `line-anchor`, a fraction of the line's growth: 0 keeps the line's start in place, 0.5 its middle, 1 its end. It may be animated.
- It applies to the tracking of its own animator only. Each glyph's tracking from an animator with `line-anchor` pulls its line back by that tracking times the anchor; the tracking of animators without one keeps the paragraph's alignment, as before. Tracking that does not reach the line (around a line's first or last glyph) is not counted, as for the alignment.
- The anchor is not scaled by how much a part is chosen: the tracking it holds already is.
- The import maps `ADBE Text Line Anchor` (percent) to it.

**Why.** The original documents Line Anchor as the alignment of an animator's tracking on each line, 0 % left, 50 % centre, 100 % right. Keeping it per animator means an animator that only animates tracking, beside another that sets a line anchor, still grows the line as the paragraph is aligned.

**What is verified and what is derived.** Measured on the corpus with `nakkash fidelity`: m548, m648 and m760 lose `ADBE Text Line Anchor` from their unsupported lists, with no content error worse on them or the ten canaries; their numbers move by less than the ledger rounds (m760 content failing 16.51 % → 16.50 %), because the anchored animators reveal blurred, transparent letters in frames the sampling rarely meets. Derived: that the anchor applies per animator rather than per line, and that it is not weighted by the choice; no frame in the corpus separates these readings yet.

**Consequences.** Scenes that do not set `line-anchor` draw as before.
