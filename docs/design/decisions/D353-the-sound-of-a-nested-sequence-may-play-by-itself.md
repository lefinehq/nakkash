### D353. The sound of a nested sequence may play by itself

- **Decision:** a clip with the sound of a sequence plays in the layer of its picture where the two are one: both on, over the same time, at the same speed and from the same moment. Anywhere else (a sound that starts before its picture or ends after it, a second copy of it, a picture that is off, left out or longer under a transition) it is a layer of its own, showing a composition of the sequence's sounds alone.
  - A composition made for a part of a sequence (one camera of several, or its sounds) says which item it is a part of, so a sequence used only in part is not taken for a second scene when no `--comp` is given.
- **Why:**
  - Letting the sound outlast the picture, or the other way round, is the commonest cut in dialogue. The import played such a sound over the time of its picture, or left it out where the two did not start together.
  - The scene has no layer that plays a composition without drawing it. A composition of the sounds alone draws nothing and needs no new key.
- **Rejected:** a layer of sound for every nested sequence. Most play with their picture, and one layer for both is what a person would write and what an edit then moves together.
