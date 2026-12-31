### D496. A draft measures a text by its line

- **Context:** a text of a draft ([D495](D495-a-scene-is-written-as-a-draft-folder.md)) has a size without a unit. Published rules turn px into it by one factor for every font. They disagree with each other, each right for the font it was found with.
- **Decision:** the size is `px × line × 172 / width`, where `line` is the ascent and descent of the font's `hhea` table in ems and `width` is the canvas's.
- **Why:** on published frames of the editor, the factor that gives the drawn size differs from font to font and follows that height. Of 13 fonts most come out between 6.20 and 6.43 on a canvas 1080 px wide, where the rule says 6.28. Four are further off: two at 7.5 to 7.7, one at 8.2, and one between 5.7 and 6.1.
- **Limits:** the four fonts that are off have no explanation yet.
