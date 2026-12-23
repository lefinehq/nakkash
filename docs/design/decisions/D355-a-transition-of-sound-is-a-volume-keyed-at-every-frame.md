### D355. A transition of sound is a volume keyed at every frame

- **Decision:** a clip of sound a transition joins plays for as long as the transition needs it, and its volume rises or falls over it, keyed at every frame: in a straight line for constant gain, and as a quarter of a sine for constant power, so of two sounds that cross the power stays the same. A clip's own level multiplies it.
  - An exponential and a custom fade are drawn as constant power, and the report says so. A transition with another name is a cut, and said too.
  - A nested sequence whose sound fades is heard by a layer of its own ([D353](D353-the-sound-of-a-nested-sequence-may-play-by-itself.md)).
- **Why:**
  - The import read these transitions and then dropped them without a word, so every cross-fade was a hard cut and every fade out an abrupt end.
  - Levels are kept in decibels between two keys, where neither curve is a line, so two keys with an ease would not give it.
  - The curves of the exponential and the custom fade are not described anywhere open. Constant power is what the editing tool uses unless told otherwise.
