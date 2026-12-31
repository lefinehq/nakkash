### D479. Shapes of a composition of nodes stay outlines until they are drawn

- **Decision:** what the importer makes of a text among shapes ([D456](D456-texts-of-a-composition-of-nodes-stand-in-space.md), [D468](D468-what-is-done-to-a-text-among-shapes.md)) as a composition layer has `"continuous": true` ([D445](D445-a-composition-may-be-drawn-where-it-lands-and-stay-whole.md)): it is drawn at the size it lands at.
- **Why:** the tools of shapes pass outlines on, and only the tool that renders them makes px, so a shape that is enlarged after others were cut out of it has edges as sharp as before. A composition layer is drawn on its own px and those are enlarged ([D122](D122-an-uncollapsed-composition-is-drawn-on-its-own-px-and.md)): a title whose letters are five times as large as they were set had edges 14 px wide, where the original's are 2 px.
- **Rejected:** `collapse`, which would let the parts of a shape blend with what is below the shape.
