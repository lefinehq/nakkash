### D532. `check` tells a key written twice

- **Decision:** `nakkash check` names each key a scene file writes more than once in one object, before its other lines: `W layers[title].fill is written 2 times, and only the last one counts`. `--json` lists them as `repeated_keys`. The exit code does not change.
- **Why:** JSON lets a key repeat and the last one wins, so a layer with two `fill`s lost the first without a word. Agents and people who edit by hand add a key that is already there.
- **Not chosen:**
  - An error when the file is read. Scenes that draw today would stop drawing.
  - Telling it from every command. `check` is where a scene is asked about.
