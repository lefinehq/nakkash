### D357. A `.fcpxml` imports as its timelines

- **Decision:** the model of [D356](D356-a-fcpxml-is-read-as-spines-of-clips.md) gives the layered project of [D350](D350-every-format-reads-into-its-own-model-and-maps-through-one.md) (`crates/nakkash-import/src/fcpxml/layers.rs`). A project becomes a composition, and so does each sequence it shows; `--comp` picks one of several projects by name. A clip becomes a layer over the time it plays, however deep in spines, lanes and storylines it hangs.
  - Its clocks are followed one into the next, as straight lines: the clip's, its `timeMap`'s, that of a source of another rate, that of the file. One speed stays a speed; one that changes is a remap.
  - Lanes stack across the whole timeline: the first lane of any clip lies over the spine of all of them.
  - A joined clip that holds one file, and changes nothing of it, is a layer of that file. Most are, and a composition for each would hide the media behind one more name.
  - What the file leaves to the application is a choice, listed in [the design page](../fcpxml-import.md#what-the-file-does-not-say). The report names each kind once in every composition where it was made, so nobody takes it for something the file said.
  - The parts of a timeline that are the same in any format (fades, levels, sequences that show themselves, keys at every frame) moved out of the `.prproj` reader into `timeline.rs`. Its results are unchanged.
- **Why:** the file is a tree of clips and the scene is a list of layers with one clock. All the difference is in when a clip plays and what lies over it, and that is settled here once for pictures, sounds and nested clips alike.
- **Not known:** no openly licensed file came with a render from the original application, so nothing here is measured. Rendered files of our own follow our reading of the format and cannot confirm it.
- **Rejected:**
  - Taking an ease's curve from what others assume of it. None says where theirs comes from.
  - A placeholder for a generator the file does not hold. It would draw nothing and be reported twice.
- **Not now:** titles and transitions, which are named in the report until they are ([D358](D358-a-title-of-a-fcpxml-is-its-words.md)); captions; effects.
