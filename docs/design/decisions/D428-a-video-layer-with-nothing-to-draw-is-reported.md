### D428. A video layer with nothing to draw is reported

- **Decision:** `check` warns with `no_frame` over the frames at which a `video` layer shows and its clip or picture sequence has no frame, before it starts or from its end on: `W no_frame shot 30-79f 1.7s >0`. What is drawn there stays nothing ([D47](D047-video-layers-play-their-clip-in-their-own-time.md)). A layer that means it says `"check":{"no_frame":"intended"}` ([D132](D132-check-measures-what-can-show-tells-copies-once-and-skips.md)).
  - A layer is measured where some of it can show on the canvas: not while it is see-through, clipped away or off the edge.
  - It needs the clip, so it runs with the pixel gates and not with the rules an edit prints. Only the clip's tables are read for it.
  - An MP4 in fragments (`moof`) plays. Its samples are those of the movie box, if it has any, then those of each fragment, with the defaults of `mvex`. A clip whose video track has no frame at all is an error.
- **Why:**
  - A clip a second shorter than its layer left the background on screen for the rest of the span, and `check` said `OK` ([#575](https://github.com/lefinehq/nakkash/issues/575)). An agent reads the report and not the frames.
  - Screen recorders and streaming tools write fragments. Their movie box holds an empty table, so such a clip opened as one with no frames: it drew nothing, and the render ended with success. The fragments' tables say what the movie box's do, in another layout, so playing them costs less to a user than an error with a command to run.
- **Not chosen:** holding the last frame, which hides that the clip is too short and is `remap`'s to ask for; an error, since a layer may outlast its clip under one that covers it, which the rule does not see.
