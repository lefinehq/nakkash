### D416. An empty composition is not a choice

- **Decision:** where several compositions or sequences are drawn by no other, those without a layer do not count. When one is left, the import takes it as the scene without being asked; when several are, it still refuses to guess and names those.
  - A project whose every composition is empty is chosen from as before.
  - `--comp` still takes any of them, an empty one too.
- **Why:** editing tools leave an empty sequence in a project, often the first. The import asked which one was meant though one alone had anything in it, and whoever took the first name of the error got a scene of no length.
