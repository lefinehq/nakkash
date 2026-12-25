### D420. What loose tools are put after is a placeholder

- **Decision:** a file of tools alone, which states no timeline, is made to be put after a picture. In one, a tool that only changes a picture (it moves, sizes, cuts, retimes, blurs or grades it, or adds grain) and has nothing wired to it works on a placeholder named after it, which the scene has as a slot.
  - In any file, a loader whose clips name no file is a placeholder too.
  - In a whole composition a tool with nothing wired to it still shows nothing, as in the application.
  - Tools of kinds the import does not know get no placeholder: one that makes a picture and one that waits for one look the same unwired.
- **Why:** a macro says which pictures it takes from outside and already got its placeholders. Tools saved without one say it only by an input left open, and the import drew them as nothing, with no slot to put a picture in.
