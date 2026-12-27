### D438. Files inside a project are saved beside its scene

- **Decision:** a project may hold pictures and fonts itself. The import saves them to `<scene>_files/` beside the scene it writes, and the scene names them from there like any other footage and font. Where no scene is written they go to a folder of the system's temporary files, named by what they hold.
  - A format hands them over as `Embedded { name, bytes, font }` of its layered project ([D350](D350-every-format-reads-into-its-own-model-and-maps-through-one.md)). The engine saves them, since a reader writes no files.
  - A name is a plain file name: no folder, no character a shell or a file system reads in its own way, and no two alike whatever their case. Files with the same bytes are one.
  - The command says how many it wrote and where.
- **Why:**
  - A scene is a text people read and change. A picture written into it as a data URL hides both, and costs an agent its context.
  - A picture that stands beside the scene can be replaced like any other.
  - The names come from a file nobody vouches for, so none may lead out of the folder.
- **Not chosen:**
  - Data URLs in a scene: they would need a second way to load a picture everywhere one is named.
  - Asking for a folder first: an import that cannot show its pictures without a further flag looks broken.
