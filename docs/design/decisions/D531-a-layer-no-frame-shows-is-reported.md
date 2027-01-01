### D531. A layer no frame shows is reported

- **Decision:** `check` warns with `unseen` about a layer that draws and that no frame shows.
  - **Its span** lies outside its composition's time: `W unseen late 0-49f starts at 75f, the end is at 50f`.
  - **Its opacity** is 0 at every frame, or it is **off the canvas** at every frame.
  - **A text** is there, and every frame it draws in is the same picture without it: something covers it whole, or it has the colour of what is behind it. Only a text that none of the samples of `contrast` shows is looked at this way, and the first frame that differs ends the search.
  - A `hidden` layer is not one, nor a layer others use, as a parent, a matte or an effect's source. A layer inside a composition is judged by its own span and its own fixed opacity, since an instance may show a part of its composition.
  - A span outside the time and a covered text are warnings and belong to what is broken ([D493](D493-check-says-what-is-broken-and-measures-the-rest.md)). Opacity 0 and a place off the canvas are measured, and so is a covered text within a composition: `M unseen controls 0-250f opacity 0 at every frame`. A layer that means it says `"check":{"unseen":"intended"}`.
- **Why:**
  - A name whose span started after the last frame, one at opacity 0 and one painted under a card all passed as `OK`. Whoever wrote them wanted them on screen, and an agent reads the report and not the frames.
  - Two of the 41 professional templates it was tried on keep a layer of controls at opacity 0, and a spare layer parked beside the canvas is an old habit. Two more keep a label or a guide under the picture of a composition, and our own phone screens hold one language under another. All are set so by hand, so they are told and not called faults.
  - It asks for no style. A scene that puts a layer where nobody can see it has made a slip, whatever film it is.
- **Not chosen:**
  - Judging a picture or a shape something covers. Films hold many such backgrounds on purpose, for a later version or under a full-frame clip, while words are there to be read.
  - An error. The film still plays, and a leftover layer harms nobody.
