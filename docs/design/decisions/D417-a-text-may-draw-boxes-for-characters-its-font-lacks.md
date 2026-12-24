### D417. A text may draw boxes for characters its font lacks

- **Decision:** a character style may say `"missing-glyphs": "box"`: a character the font has no glyph for is then drawn as the font's own sign for a missing glyph (its glyph 0, mostly a box), with the advance that has. Without it such a character is an error, as before ([D33](D033-text-is-shaped-from-font-assets.md)).
  - An import writes it into each text that shows a character its font has no glyph for, once the fonts are chosen ([D40](D040-missing-fonts-are-substituted-at-import.md)), and reports the characters. The words stay in the scene as they are.
  - No other font is ever asked for the character: a scene is still set in the fonts it names alone.
- **Why:** one emoji, or a title in a script the substitute does not cover, kept a whole imported project from being drawn. The rest of it is worth seeing, and the boxes show what is missing where it is missing.
- **Why a key of the style:** replacing the characters would lose the words, which a slot holds for the next variant; leaving them out would hide the gap. A scene written by hand still fails where a glyph is missing, since there it is a mistake.
- **To have the glyphs:** import again with a font that has them.
