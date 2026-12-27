### D433. An import keeps the optical kerns its project stores

- **Decision:** the style key `optical-pairs` gives optical kerning the kern of a pair outright, `{"AT": -80}` in thousandths of an em, by the two characters as they are drawn. A pair it does not name is measured from the shapes, as before ([D176](D176-optical-kerning-from-glyph-profiles.md), [D216](D216-optical-kerning-soft-minimum-and-text-layout-refinements.md)).
  - An import reads the kerns from the project's stored lines (evidence `OK2`) and writes, for each font of a text, the pairs that text holds.
  - A stored segment is read only when it has one glyph and one space for each of its characters. Small capitals and scripts are left to the measured kerning.
- **Why:** D176 took the project to store only each line's width and fitted a model to the sums. It stores every pair's kern, so there is nothing to estimate: the model set some pairs too far apart (`AT` in `m716`) and gave a pair with a space no kern at all, where the original closes it by up to 80 thousandths.
- **Why pairs, not positions:** the words of an imported title are there to be changed. A pair's kern still holds in the next word it appears in; a position does not.
- **Why only for `optical`:** the font's own kerning is in the font, and the project does not store it.
