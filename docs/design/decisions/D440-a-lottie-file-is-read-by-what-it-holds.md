### D440. A Lottie file is read by what it holds

- **Decision:** `.json` and `.lottie` files open with `inspect` and `import` like every other format ([D350](D350-every-format-reads-into-its-own-model-and-maps-through-one.md)), into a model of their own.
  - A `.json` file is one by its keys: a frame rate, a last frame and layers, and not the `nakkash` a scene starts with. A `.lottie` file is an archive with a manifest and animations; one that holds several gives a composition for each.
  - Reading is lenient, as the player is: a number may be a list of one, a flag `0` or `true`, and a value that cannot be used counts as left out. Text that is not JSON, or an archive that does not open, is an error with the reason.
  - Every key the reader does not know is counted, and the report names it.
  - What old exporters wrote otherwise is read by the version the file states: colours to 255, texts without keys, paths that say elsewhere whether they are closed.
  - The bounds are on what a small file can ask for: how deep it nests, how many layers its compositions become, how much media it holds.
- **Why:** the format has a specification, but the files are older than it, and what people have is what exporters wrote. A strict reader would refuse files that every player shows.
- **Not chosen:** velato (0.13), the most downloaded crate that reads the format on its own. Its page lists texts, pictures inside the file, dashes and separate positions as missing. A reader that stops at what its renderer draws cannot give the report an import owes. The other crates were not looked into.
