### D356. A `.fcpxml` is read as spines of clips

- **Decision:** nakkash reads `.fcpxml` files, the XML a video editor hands its timelines on in, into a model of its own (`crates/nakkash-import/src/fcpxml/model.rs`): sequences, the spine of clips each has, the clips connected to those by lane, and the files, templates and effects they name. `nakkash inspect` prints it, as every format's model ([D350](D350-every-format-reads-into-its-own-model-and-maps-through-one.md)).
  - A clip keeps the clock the file gives it: its offset on the clock of what it is in, its start on its own, and its keys, its retiming and what hangs on it on its own too. The model does not turn them into one time, so what `inspect` prints can be held against the file.
  - What an attribute stands for when it is left out follows the format's published document type.
  - A clip whose times do not read, a source the file lacks and a setting the reader does not know are named, each with its place. Keywords, ratings, notes and collections say nothing of the picture or the sound; they are counted.
  - A folder that stands for one project (`.fcpxmld`) is read as the `Info.fcpxml` in it. A format says so itself (`Format::bundled`).
- **Why:** the file nests clips in clips, each on a clock of its own. Read straight into layers, a mistake in one clock could not be told from one in what the import makes of it.
- **Hardening:** a document type may name itself, as nearly every one of these files has it do, and nothing more: one that declares an entity, or anything else, is an error, and a file it names is never opened. 256 MiB of XML, 12 million nodes, 64 clips inside or on one another.
- **Evidence:** the layout was read from 150 openly licensed files, versions 1.1 to 1.15. Where they leave a question open:
  - Which clips in a lane of a synchronised clip were joined into it, and which were connected since, the file does not say. One that lasts at least as long as the clip counts as joined.
  - The keys of an opacity or a volume never state a curve there, and are taken as straight, though the document type's default is a smooth one.
- **Rejected:** a parser of its own for the XML; the one `.prproj` uses has the bounds already.
