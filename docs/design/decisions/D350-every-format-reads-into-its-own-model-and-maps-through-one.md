### D350. Every format reads into its own model and maps through one

- **Decision:** An import has two halves with one interface between them (`crates/nakkash-import/src/format.rs`):
  - A `Format` recognises its files by their first bytes and reads one into a model of its own, an `Opened` file. `nakkash inspect` prints that model, and its JSON.
  - An `Opened` file gives its content as a `Layered` project: compositions of layers, with properties, effects by match name, text and keys, in the model the `.aep` reader already fills, plus the panel of a template and a list of what the format could not carry over. The one mapper (`map.rs`) turns that into a scene, with the same tables, slots, checks and report whatever the format.

  `nakkash import` and `nakkash inspect` choose the format by what the file holds, never by its name. A new format is a module that implements the two traits and a line in `FORMATS`.
- **Why:**
  - Effects, blend modes, eases, masks, text runs, footage, slots and the report are the same work for every tool that composites layers. Written once, a fix or a new effect row serves every format, and a number checked against one tool's render is not guessed again for the next.
  - The formats themselves have little in common: a chunk tree, a list of linked objects, a script of nodes. A reader that fills a model of its own can be read, printed and tested against its file without a word about scenes.
  - A file with a wrong extension, or none, still imports, and a file no reader knows is refused with the list of those there are.
- **Not chosen:** a mapper per format, which is a copy of the tables per format; a new neutral model between all of them, which would rename what the `.aep` model already holds and lose what it keeps exactly (key eases, spatial tangents, text runs); reading a format by turning its files into `.aep` first.
- **Consequence:** The layered model is the shared contract, so a format's reader works in its units: positions in px of the composition, scale in percent, match names as they are. What a format has and the model does not is a `Note`, which opens the report of an import whose scene draws it.
