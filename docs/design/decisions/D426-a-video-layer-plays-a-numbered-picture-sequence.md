### D426. A video layer plays a numbered picture sequence

- **Decision:** a `video` may name a picture sequence, with the range of the files' numbers in brackets: `smoke/smoke_[0001-0120].png`. Each file is one frame; the layer's `frame-rate` says how many play a second, 30 unless given. Everything else is a video layer's ([D47](D047-video-layers-play-their-clip-in-their-own-time.md)): its time, `remap`, box and fit.
  - An `.aep` stores a sequence as its folder, the letters before and after the numbers, and the first and the last number. It is read as such, and imports as a video layer at the project's frame rate.
  - Its files are looked for as other footage is ([D41](D041-image-layers-name-their-file-and-carry-their-box.md)): in the stored folder, else under the project's folder. A folder counts when it holds a file for every number, all written with the same count of digits, and the one sharing the most of the stored path wins.
  - The names come from the project, which is not trusted: letters that hold a path separator are refused, only names found in a listed folder are used, and a range is compared with the files there, never counted through.
  - When a file is missing the layer draws nothing, and the report says that the sequence is not whole.
- **Why:**
  - A sequence was taken for a clip whose file has the folder's name, which no file has, so it was reported as not found with its files there. On the local corpus two samples have sequences beside the project: one went from 9.7% error to 0.6%, the other from 1.15% to 1.12%.
  - The range is in the path, so the scene names every file it needs. A path to the first file would make what is drawn depend on what else lies in the folder.
  - One string keeps slots, variants and relocation as they are.
  - `cutout` and `tracks` are refused, since a bake is known by the hash of one file.
- **Not now:** a sequence with numbers missing (the original shows a placeholder for those), one put in order by name and not by number, and the sequences other project formats name by their first file.
