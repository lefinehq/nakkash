### D351. A `.prproj` imports as its sequences

- **Decision:** nakkash reads `.prproj` projects itself. The file is unpacked and parsed within fixed bounds, its objects are followed from each sequence into a model of tracks, clips and components (`crates/nakkash-import/src/prproj/model.rs`), and that model gives the layered project of [D350](D350-every-format-reads-into-its-own-model-and-maps-through-one.md):
  - A sequence becomes a composition; `--comp` picks one by name, and by default it is the one no other shows. A clip becomes a layer, its motion and opacity the layer's transform, its effects the layer's by the match names they share with `.aep`.
  - A graphic becomes a composition of its texts and shapes, so they stay live text and paths, and their words and colours become slots.
  - Where a clip's chain does something one layer cannot, in the order it applies there, the clip becomes two: a composition of its own with what applies first, and a layer that shows it with the rest.
  - What the reader or the scene does not have is named in the report with its place. An effect no table knows is left off its clip, never the clip.
- **Why:**
  - The layout is not published, and the libraries that write these files know a small part of it. Reading objects by link and refusing nothing but a damaged file keeps a project usable when a part of it is new to the reader.
  - Effects are stored under the match names and parameter numbers the `.aep` mapping already has, so they need no second table.
  - A sequence is the unit an editor renders, as a composition is, so nested sequences need nothing of their own.
- **Bounds:** 256 MiB unpacked, 12 million XML nodes, no document type, 4 million links followed (a shared value costs its length), a million frames keyed one by one, 100,000 layers copied into mattes. A project past the first four is refused; past the others, it is imported and the report says what was left out.
- **Not now:** masks on effects, blending in linear light, frame blending, colour correction effects, captions, transitions other than dissolves and dips, writing a scene back into a `.prproj`.
