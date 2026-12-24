### D419. A still of an `.fcpxml` is held however long its asset is said to last

- **Decision:** where the file an asset of an `.fcpxml` names holds one picture, by its extension, the import takes it as a still: it runs no time of its own and every clip of it shows the same picture. The length the asset states is only how long a clip of it lasts that states none.
- **Why:** programs that write these files give a photo a length, often the timeline's. An asset with a length was taken as a clip, and one of a picture format as a sequence of numbered pictures, which is not read, so the photo was left out. An asset names one file, never a sequence.
