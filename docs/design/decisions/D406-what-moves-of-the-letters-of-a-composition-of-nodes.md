### D406. What moves of the letters of a composition of nodes

- **Decision:** a `TextPlus` keeps every setting of its letters over time, where the import used the first key of most. A text layer's style holds still, so what moves is an animator over it:
  - **`CharacterSpacing`** that is keyed is an animator's tracking in px, `(CharacterSpacing - 1) * Size * w` as in [D388](D388-a-text-of-a-composition-of-nodes-is-sized-by-its-line.md), around each letter. A line keeps the side it hangs from, and no space is added at its ends.
  - **`Red1`, `Green1`, `Blue1`** that are keyed are an animator's fill over all letters.
  - **`Start` and `End`** hide the letters before the one share and after the other, by an animator of opacity 0 with a range.
  - **`CharacterAngleY`** turns each letter about its own upright middle.
  - **`AngleZ`** turns the text about its centre, counter-clockwise. **`AngleX` and `AngleY`** make it as low or as narrow as it is seen from far away.
  - **`Font` and `Style`** that are keyed make one text layer for each font, over the time it holds. All of them have the same words, place and animators.
- **Why:** titles start with their letters pushed together or apart and end as they are read, so the first key is the one value that is never meant to be read. A button that changes colour had a white text on white.
- **Why one layer for each font:** a scene keys the words of a text, not their font, and lines are laid out in one font. A layer for each is exact and stays editable.
- **Evidence:** the units are those of D388 and of the static settings. The write-on range is described in the application's published manual: a text is written on by its `End`, and taken off by its `Start`.
- **Not confirmed**, as no original frame shows it:
  - How deep a text looks that turns about `AngleX` or `AngleY`. The report names it. So is the slant that both make together, which is left out.
  - That the letter a write-on range ends in is as faint as the share of it that is written, rather than there or not.
- **Not read, and named:** `CharacterAngleX` and `CharacterAngleZ`, since no file shows the point a letter turns about; a `LineSpacing` that is keyed.
