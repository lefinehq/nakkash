### D401. The compositions of a project of timelines import

- **Decision:** a `.drp` opens as any other format ([D350](D350-every-format-reads-into-its-own-model-and-maps-through-one.md)), and the compositions of nodes its clips keep become compositions of the project, each under its clip's name. They take the path of a `.comp` from there on ([D361](D361-a-composition-of-nodes-imports-as-stacks-of-layers.md)), so a clip's composition gives the same scene as the same composition in a `.comp`.
- **How the file is laid out**, as the samples show it:
  - A zip archive with a `project.xml`, an XML file for each timeline and one for each folder of media. The reader looks in every XML file, so it needs no list of where clips are.
  - A clip, generator or transition has a `CompositionTable`, whose `CompositionBA` is hexadecimal digits: a size, and a zlib stream of a table of named values. That table's form is the public serialisation format of a widespread open application framework.
  - A version in it is the text of a composition, and its tools as a second zlib stream after it. `ActiveCompositionIdx` says which version the clip shows.
- **Told apart by content:** a zip with a `project.xml` and no `definition.json`. It is asked before `.mogrt`, which takes any other zip.
- **One panel for each composition.** A layered project had one panel for the whole file. It may now have one for each composition, and an import takes that of the composition it makes a scene of; the published inputs of the other clips are neither slots nor left out.
- **No composition is chosen silently.** Of several the import asks for one, as it does for an `.aep`.
- **Bounds:** 256 MiB for a file of the archive and 1 GiB for all of them, 256 MiB for all compositions unpacked, 10,000 clips. Every length is checked against the bytes there are, and an unpacked size against the one stated. The bounds of a `.comp` on values, layers, keys and the steps of expressions hold for all compositions of a file together. A document type that declares anything is refused, as in the other XML formats.
- **Damage is an error** that names the file of the archive and the clip. So is a kind of value in the table that is not known, since what follows it cannot be found.
- **Not read:** the timelines, which every report says; the grades, fades and transforms of clips; and the picture size and rate of a timeline, which a composition that states none takes as a `.comp` would.
- **Evidence:** all 34 projects at hand open or are refused for holding no composition. Of a template that is a project of ten clips, each gives the same scene, value for value, as its composition taken out by hand into a `.comp`.
