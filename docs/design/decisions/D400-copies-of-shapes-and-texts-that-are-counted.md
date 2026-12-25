### D400. Copies of shapes, and texts that are counted

- **Decision:** two things the `.comp` and `.setting` import passed over are carried over.
  - **`sDuplicate`** is a `repeater` beside the shape in its group. It draws the shape and `Copies` more, each a step further: `XOffset` and `YOffset` in widths of the picture with y up, `XSize` and `YSize` as factors, `ZRotation` counter-clockwise, about the middle of the picture. All of them may be keyed. At most 10,000 copies are made.
  - **Expressions** ([D362](D362-one-line-expressions-of-a-composition-of-nodes-are-evaluated.md)) know `#text` and `text:len()`, the length of a text in bytes; `text:gsub(from, to)`, which replaces a part of it; and `\n`, `\t`, `\r`, `\\` and quotes in a quoted text. Together they count the lines of a text, by which files keep a title of several lines in its place.
  - `LineSpacing` and `CharacterSpacing` of a text read as 1 where the file leaves them out.
- **What stays out of the evaluator:** `gsub` takes plain characters, and signs escaped by `%`. A pattern that stands for other characters, a replacement with `%`, a third value, and handing its two results on to `tonumber` are refused and named. So it stays without a loop of its own, and a text stays within 4096 bytes.
- **Evidence:**
  - That `Copies` does not count the shape itself is in how files use it. Dashes 0.00625 apart run along the side of a box and end where separate dashes go round its corner: with 17 copies the gap to the corner is 0.00625 when 18 are drawn, and twice that when 17 are. One file turns its only copy by 180 degrees, which would draw nothing otherwise.
  - The syntax is that of the public manual of the files' scripting language.
- **Not confirmed:** copies that move and turn or grow at once. A `repeater` gives copy `n` the move and the turn `n` times, both from the first; the original may take each step from where the one before ended. No file at hand does it with a render to compare, so it is named in the report.
