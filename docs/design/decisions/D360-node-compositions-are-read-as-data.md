### D360. Node compositions are read as data

- **Decision:** nakkash reads `.comp` files, whole compositions of nodes, and `.setting` files, some of their tools, with a parser of its own (`crates/nakkash-import/src/nodes/table.rs`). Both are text in the syntax of a scripting language, and the parser takes only the part of it that states values: tables, named constructors, `ordered()`, strings, numbers, `true`, `false`, `nil` and bare names. A call, an operator or a statement is an error with its line. Nothing in a file is ever run: a script in a control is passed over, and an expression is kept as its text and named, not computed.
  - The tables become a typed model of tools, inputs, links, splines with their handles, paths, clips, and groups and macros with the inputs they publish (`nodes/model.rs`), in the file's own units. `nakkash inspect` prints it, as every format's model ([D350](D350-every-format-reads-into-its-own-model-and-maps-through-one.md)).
  - A `.comp` is recognised by its first words, `Composition {`, and a `.setting` by `{ Tools =`, past a byte order mark and comments.
- **Why:**
  - These files are passed around as templates, so opening one must be safe. The scripting language would run whatever it holds.
  - A file states only what differs from its application's defaults. The model keeps that difference, an input left out is not there, so that a default is decided in one place, where the picture is made, with the evidence for it.
- **Bounds:** 256 MiB of text, 8 million values, 128 tables inside one another. The largest of the 303 openly licensed files at hand has 43 thousand values and nests 22 deep.
- **Evidence:** the syntax was read from those files, saved by versions from 7.5 to 21.1. Property tests cut and overwrite parts of a composition and put its tokens in any order.
