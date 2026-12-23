### D354. An adjustment clip lies under the picture it dissolves with

- **Decision:** a dissolve between an adjustment clip and a picture that covers the frame has the adjustment whole and beneath, for as long as the dissolve lasts, and only the picture fades, in or out. Where the picture does not cover the frame, both fade.
  - Between two adjustment clips each fades by itself, and the report says that what is below shows through at half way.
  - An adjustment clip whose opacity is keyed and fades too has the product of both, keyed at every frame.
  - The blend mode of an adjustment clip without effects is reported. It still changes nothing.
  - A clip whose blend mode is not normal no longer counts as covering the frame, so what it dissolves from fades out under it.
- **Why:**
  - An adjustment works on what is below it. With the picture beneath, as any other clip of a track has the one before it, the adjustment changed the very picture it was replacing, and that picture was then gone all at once.
  - With the adjustment beneath, the frame is the sum a dissolve is: the picture by its share and the adjusted tracks by the rest.
  - The product is not a curve either stream holds, so it takes keys of its own. A layer in a composition of its own, which other clips get, would leave the adjustment nothing to work on.
- **Rejected:** a copy of the tracks below for each of two adjustments that dissolve, which would be exact: it doubles what an edit has to keep in step for a half second between two looks.
