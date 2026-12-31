### D485. The box of a text is a shape where a part of its outline is drawn

- **Decision:** where a composition of nodes draws a part of the outline of texts that are no more than their boxes, joined or not, the importer measures the texts in the scene it wrote first, as it does for expressions that read a text's size ([D457](D457-the-rest-of-the-titles-of-a-drp.md)), and draws each box as a rounded rectangle of that size. Its outline starts at the upper left and runs clockwise.
- **Decision:** the rectangle a text covers with `extents` is that of the boxes behind its words, where it has any.
- **Decision:** what is measured of a text lies where the text hangs in its font: until now its rectangle was that of a text that hangs from its first line.
- **Why:** a box is as large as the words in it, so it is known only once these are set in their font; and only an outline can be joined with another and drawn in part.
- **Accepted:** such a box no longer follows its words when they are edited. Everywhere else a text's box stays part of the text.
