### D358. A title of a `.fcpxml` is its words

- **Decision:**
  - A title becomes a composition of its texts as live text layers, set in the styles the file states and placed by the values it gives the template: the text's place, scale and anchor, and its margins where it flows between them. The template is named in the report once in each composition, since what else it draws, and how it moves the words, is not in the file.
  - A transition is what its effect's code says it is, whatever name it was saved under: a dissolve, or a fade through black. One that names no effect goes by its name. Any other is a cut, and noted.
  - Pictures and sounds are joined apart. A transition crosses the sounds only where the file has it do so, as the volume of [D355](D355-a-transition-of-sound-is-a-volume-keyed-at-every-frame.md).
- **Why:**
  - The words are what an edit changes and what a person looks for first. Text in about the right place, said to be so, is worth more than an empty frame.
  - Names are saved in the language of the application. Of the files read, one calls its dissolves by a French name and one calls them `Transition`; the code is the same in all of them.
- **Not known:** that a template measures in px of the frame, and that a text hangs from its first baseline. The values in the files fit frames of both 1080 and 2160 lines read so, and no render confirms it. The curves of a crossfade are ours too.
- **Rejected:**
  - Drawing the usual look of the commonest templates. We would be drawing from memory what the file does not hold.
  - A title as one text layer in its place in the timeline. A title may have several texts, and its clip's own transform moves them all.
- **Not now:** values of a title over time, captions, transitions by template, the look and ease of a dissolve.
