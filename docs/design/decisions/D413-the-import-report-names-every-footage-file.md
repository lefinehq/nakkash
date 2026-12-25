### D413. The import report names every footage file

- **Decision:** the report of an import lists each footage file that layers of the scene show or play, once, under `media`: the path as the project stores it, whether it is an image, a video, an image sequence or a sound, its size, frame rate and length as the project states them, the layers it is on, and the file the scene uses or why it uses none.
  - The printed report lists those without a file it can use, all of them, since each is a file to look for.
  - A place left open for a picture, as a template has, is listed by its name. It has no path.
  - It is the same for every format, since all of them map through one model ([D350](D350-every-format-reads-into-its-own-model-and-maps-through-one.md)).
- **Why:** the report said that a layer's footage could not be found, and on which layer, but not which file. Someone who has the media had no way to learn what to put where.
- **What it is not:** a project's files that no layer of the imported composition uses are not listed. What the project does not state (`size`, `frame_rate`, `duration`) is `null`, never a guess.
