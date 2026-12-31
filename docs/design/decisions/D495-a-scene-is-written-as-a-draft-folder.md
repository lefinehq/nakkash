### D495. A scene is written as a draft folder

- **Context:** scenes come from many formats, and until now went back only into the `.aep` project they came from ([D45](D045-export-patches-the-project-it-came-from.md)). Many people finish their videos in an editor that keeps a project as a folder: `draft_info.json`, one timeline as plain JSON, and its media. There is no public description of it ([what is known](../draft-export.md)).
- **Decision:** `nakkash export --draft` writes any scene as a new folder of that kind.
  - **What the editor has too stays what it is.** Texts, pictures, videos and sounds can be edited there, also when they lose something by it. `--draw` draws a layer instead.
  - **What it has not, nakkash draws:** a shape that keeps its form once, as a clear picture that moves by keys; anything else as a clear clip of the whole canvas.
  - **Nothing is lost in silence.** The report has every layer: what it became, what of it does not go over, and what to look at because the format is not known well enough.
  - **Motion is fitted, not copied.** No track of a scene holds where a layer lands: parents, expressions, springs and compositions move it too. Its place is read at every frame, and fitted with the fewest cubic spans that pass each within a quarter of a px, cut first where the scene has keys.
- **Other ways:** a clip of the whole film opens everywhere and cannot be edited. One key a frame is simpler and exact, and nobody can edit it either. Writing into a project the editor made keeps its version, and needs such a project from everyone.
- **Limits:** only writing. A draft some versions encrypt is never read. Clear clips need the encoder of macOS; elsewhere the layers that need them are listed as left out. Checked in one version of the editor, on macOS ([what was seen](../draft-export.md)).
