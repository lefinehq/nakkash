### D403. A face is found however its style is spelt

- **Decision:** `Lato-Semibold`, `Lato-SemiBold` and `Lato-Semi Bold` name one face, in a render, an import and `nakkash fonts fetch` alike. A name is looked up in this order:
  1. the face whose PostScript name it is, letter for letter;
  2. the family it names, at the weight and slant asked for;
  3. the first face that answers to it by a name its font gives it ([D61](D061-a-font-is-found-by-the-names-its-face-gives-itself.md)).
- **One comparison.** Names of faces, families and font files are all compared by `name_key`: in lower case, letters and digits only. There is no list of spellings, so `Extra Light` and `ExtraLight` need no entry.
- **A family comes before the names of a face**, so `Lato` at a weight the family lacks stays an error that lists its weights, and is not set in the regular.
- **A fetch reads the files whose names compare equal**, then finds the face through the render's own lookup, so it locks the face the render sets. The lock and an imported scene name it by its own PostScript name.
- **Why:** a project that stores a family and a style, as `.comp` does, writes the style as its application lists it, `Semibold` for a file called `SemiBold`. The import knew such a name when it was given the font, but the fetch passed over its file, so the text was set in a substitute.
- **What does not change:** a name that found its face before finds the same one. Only names that found none are looked up further.
- **Not now:** words for one weight that are different words, such as `Demi` and `SemiBold`.
