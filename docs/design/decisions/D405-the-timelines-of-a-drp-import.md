### D405. The timelines of a `.drp` import

- **Decision:** a `.drp` opens with its timelines. Each becomes a composition of layers, as a sequence of a `.prproj` does ([D351](D351-a-prproj-imports-as-its-sequences.md)), and a clip that keeps a composition of nodes ([D401](D401-the-compositions-of-a-project-of-timelines-import.md)) shows it there. A composition that is on a timeline is no longer a scene to choose; `--comp` still takes it by name.
- **A composition of nodes that states no size or rate** takes those of the timeline its clip is on. As a `.comp` by itself it takes the usual ones.
- **No description of the format is published.** So the reader takes what the files at hand settle, by agreeing with one another or by sums that come out only one way, and names the rest in the report by its number and value. How sure each part is stands in [what is read](../drp-import.md#how-sure-each-part-is).
- **What was established**, on 34 projects saved by versions 15 to 21:
  - `Start`, `Duration` and `In` of a clip are frames of the *timeline*, also where its source has another rate. A clip of 25 frames a second on a timeline of 24 ends on the last frame of its source only so.
  - The start and length a timeline states are those of its clips, in all of the about 40 timelines.
  - A picture's zoom, position and crop, and how it mixes, are numbered parameters of filters. The parameters of each filter are as many as the application's published guide for scripts lists, and the choices of the mix have the numbers it gives.
  - A position is a fraction of the frame, a crop on the right a fraction of the picture: positions come to whole pixels so, and the two halves of a split screen meet. **Zoom, position and crop occur in one project only**, on a handful of clips. They are read because its layouts close only this way, not because files agree.
- **One mask for a crop.** Cutting a picture's sides was part of the `.fcpxml` import. It moved to the shared `timeline.rs`, and both use it.
- **An empty composition is a placeholder only where a designer made it.** An import offers a slot for a composition without layers whose name says it is a screen or a logo. The sound of a clip called "Split Screen", whose file is not found, was offered so too. Compositions a reader makes to show part of another no longer are.
- **Zstandard is a new dependency.** Settings are packed with it. `ruzstd` only unpacks, is written in Rust and has an open licence.
- **Bounds:** a packed message unpacks to 16 MiB at most and refers back as far at most, and all of them count against the 256 MiB of D401. A project has at most 200,000 clips and transitions, no clip lies further than 2,000,000,000 frames out, and a clip names at most 100 settings.
- **Damage:** a clip whose place does not read is an error with the file and the clip. Any other value that does not read is named, and the usual one stands.
- **A project whose timelines are all empty** is refused, with that reason.
- **Not read:** see [what is left out](../drp-import.md#what-is-reported-and-left-out).
