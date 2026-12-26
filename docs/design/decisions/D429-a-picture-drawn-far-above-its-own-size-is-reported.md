### D429. A picture drawn far above its own size is reported

- **Decision:** `check` warns with `upscale` over the frames at which an `image` or `video` layer draws its file at more than 2 times its own size: `W upscale shot 12-40f 3x >2`.
  - The size is the file's own: the clip's or the picture's pixels, not the layer's `box`.
  - The scale is how many canvas px one px of the file covers in the direction it is stretched most, at the middle of what the layer draws. It counts `crop` and `fit`, the layer's transform, its pivots, and the compositions around it with their cameras.
  - When more than three layers of one composition break the rule, their `comp` layer is named instead, once for each stretch of frames.
  - Vector footage is not measured. A layer that means it says `"check":{"upscale":"intended"}` ([D132](D132-check-measures-what-can-show-tells-copies-once-and-skips.md)).
- **Why:**
  - A push-in on a clip or a screenshot goes soft beside text and shapes, which are drawn at the output's resolution, and nothing in the scene says so: the box and the scale are both whole, and the file's size is in neither ([#578](https://github.com/lefinehq/nakkash/issues/578)).
  - The direction stretched most is the one that looks soft, so a picture stretched one way is reported too.
  - A film's frames each on a layer of their own gave one finding a frame: 447 lines on one showcase film.
- **Not settled:** the limit. At 2 a 1080p clip fills a 4K frame, which is common and passes. Of the five showcase films, three have no finding. The other two have backdrops of soft light drawn at 2.1 to 3.8 times their size, whose softness is meant, and two pictures played frame by frame that reach 2.09 and 2.19. It is a warning for that reason.
- **Not chosen:** a rule at 1, which every scene that uses a picture at its canvas's size and moves in by a few percent would break.
