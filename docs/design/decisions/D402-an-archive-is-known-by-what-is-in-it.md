### D402. An archive is known by what is in it, and a `.drfx` imports

- **Decision:** a zip archive is told by the list of its files, not taken for a `.mogrt` as before:
  - `definition.json` makes it a **`.mogrt`** ([D53](D053-a-mogrt-imports-as-its-project-with-its-controls-as-slots.md));
  - `project.xml` makes it a **`.drp`** ([D401](D401-the-compositions-of-a-project-of-timelines-import.md));
  - any `.setting` makes it a **`.drfx`**, a bundle of titles, generators, effects and transitions;
  - any other is in no format the import reads, and the error lists those there are. One whose list of files does not read still goes to the `.mogrt` reader, which says so.
- **A `.drfx`** opens as one project with a composition for each `.setting`, under the name of its file. Each imports as it does alone, with its own controls as slots. Of several, `--comp` names one. The pictures beside them, which the application shows in its browser, are not read.
- **Bounds** are those of one `.setting` ([D360](D360-node-compositions-are-read-as-data.md)) for all of a bundle together: bytes, values, layers, keys and the steps of expressions. A damaged file is an error that names it.
- **A file without a picture says what it ends in.** A composition of 3D tools, or of tools that only compute text and numbers, gives nothing the import can draw. The error now names the kinds of those tools, instead of only saying that there is no composition. Of 38 files refused so far, 36 end in 3D tools, plug-ins, tools of text and numbers, or a filter or output with nothing wired to it. The other two ended in a `KeyStretcher`.
- **A `KeyStretcher`** on a picture hands it on, named in the report. It keeps the start and end of an animation at their speed when a clip is made longer; at the length the file was made for, it changes nothing.
- **Evidence:** the seven bundles at hand. Six import; one is made of 3D tools and is refused with their names.
