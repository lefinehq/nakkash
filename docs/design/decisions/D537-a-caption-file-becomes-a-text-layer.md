### D537. A caption file becomes a text layer

- **Decision:** `nakkash captions <scene> <file>` lays a caption file into a scene as one text layer, whose words are keyed ([D92](D092-a-text-layer-words-may-be-keyed.md)).
  - **Files.** SRT and WebVTT, and JSON that gives words or sentences their `start`, `end` and `text` (or `word`) in seconds, as a list or under `words` or `segments`, which is how speech recognition writes them. They are told apart by what they hold.
  - **Times.** The words of a file with lines come and go as it says. Lines that overlap stand one above another. `--at 1s` puts the file's time 0 at 1 s, where the voice's layer starts.
  - **Single words** are put together into cues of up to two lines, never over a pause of 0.6 s or the end of a sentence. `--words 1` shows them one by one, and `--words 3` at most three at once. A file that times only its lines is refused there, since the times of its words would be made up.
  - **The layer** is called `captions` unless `--id` says otherwise. A new one is white with a soft shadow, centred low on the canvas, higher on a tall one, where the app it is watched in covers the foot. A text layer of that id that is there already keeps its look, its place and its other keys, and gets the new words.
- **Why:**
  - Films that talk need captions, and most are watched muted. Until now every line was a layer with a span of its own, written by hand or by a script each project made again.
  - One layer is one place to set the font, the colour and the position, and a new take of the voice is one command.
- **Not chosen:**
  - A key that names the caption file, read when the scene is. The words would be out of sight of `check`, of slots and of whoever edits the scene.
  - Lighting up each word within its line. It needs a style for each key of the words, which the format does not have yet.
  - Recognising speech. It takes a model, and the tools that do it write these files.
