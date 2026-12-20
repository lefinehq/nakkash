### D146. A text animator may change the characters it chooses

**Status:** accepted, 2026-12-09.

**Context.** Imported terminal and "decode" titles scramble their words before they settle: an animator moves each chosen character along the alphabet (character offset), turns it into a code point (character value), and a noise selector picks how much each character is chosen, frame by frame. Selectors may also run over the characters in a shuffled order. The scene had none of these: the importer reported them unsupported and the words stood still.

**Decision.**

- An animator's `char-offset` and `char-value` are two more of its properties, scaled by the choice like the rest; its `char-range` (`case-and-digits` or `unicode`) and `char-align` (`left`, `center`, `right`, `kerning`) are settings. The groups an offset wraps within are a table (`nakkash_scene::characters::GROUPS`), the alignments a table of fractions of the room.
- The layout does not change. Each glyph keeps its place; a changed character draws the glyph its run's font has for it, placed in the old glyph's room by `char-align`, or, for `kerning`, given its own advance, the difference moving the rest of its line along as tracking does (the line keeps its alignment). A character the font lacks is not drawn; nothing falls back to another font.
- `wiggly` is a third kind of selector. Its noise is a value noise on a plane of time (in wiggles) and parts (each `1 − correlation` from the last), hashed with SplitMix64, so every platform and every render agree.
- A `range` has an `order` setting, `first` or `random`, and a `seed`. A random range shuffles the parts with the same shuffle an animator's `random` stagger order takes.

**What is verified and what is derived.** Measured against the original's rendered frames only as whole frames (`nakkash diff`): no glyph-for-glyph reference exists. Derived, and open to a measurement that shows otherwise:

- the codes of the import's `char-align` (1 left, 2 center, 3 right, 4 kerning, the menu's order; the default is left) and `char-range` (1 preserve case and digits, 2 full Unicode);
- that a part-chosen value interpolates code points, clamping the choice to 0 to 1 as a colour does (a wiggly selector's negative choices leave characters alone: the original's decode frames show few changed characters at a time, and a signed value scrambled far more of them), and that a part-chosen offset is signed and rounded half away from zero; that `case-and-digits` wraps offsets only, not values; and the symbol groups;
- the wiggly selector's noise and how correlation and the phases act on it, and the shuffle of a random order: the original's generators are not published, so the scene's scramble has the original's look and timing, not its exact characters;
- the match names of a wiggly selector's rows the two projects at hand leave out (`ADBE Text Wiggly Max Amount`, `… Temporal Phase`, `… Spatial Phase`, `… Wiggly Lock Dim`, `… Wiggly Random Seed`).

**Consequences.** A text animator under a random order may move parts in depth again: [D114](D114-a-text-animator-moves-parts-in-depth-under-the-camera.md) dropped that depth only because the order was missing. Alignment by `kerning` does not rewrap box text, and the new glyph is not kerned against its neighbours.
