# Cuts

Eight ways to turn one picture into the next, each a scene in [`cuts/`](../cuts) that passes `nakkash check` and needs no media. They share the material of an invented ferry timetable. Copy the layers that do the work and put your product's pictures in place of the drawing.

Look at one before using it. Name the frames of its move, from the table:

```sh
nakkash render cuts/open-a-seam.json --frames 32-76 --sheet seam.png --columns 6
nakkash render cuts/open-a-seam.json --out seam.mp4
```

## Choose by what must be understood

| The viewer must see that | Scene | How it is built | Move |
|---|---|---|---|
| two views show one thing | [`resolution-cut`](../cuts/resolution-cut.json) | one filter layer of `mosaic` over both; the pictures swap at its coarsest frame | 42-62 |
| an action grew into a whole scene | [`advancing-matte`](../cuts/advancing-matte.json) | a hidden field, `ramp` then `mosaic` then `levels`, is the new picture's `luma` matte | 34-60 |
| the sentence is about this | [`open-a-seam`](../cuts/open-a-seam.json) | words move apart, a `mask` opens on the picture between them, then on the frame | 32-76 |
| many values changed at once | [`moving-bands`](../cuts/moving-bands.json) | each row and its replacement on one pivot; the selected row leaves first | 36-68 |
| the same thing is used again | [`shape-transfer`](../cuts/shape-transfer.json) | one `path` track between two outlines with the same number of points, on a curved move | 42-74 |
| this part of the line matters | [`focus`](../cuts/focus.json) | an 18 px shift and a `gaussian-blur` that ends in 11 frames | 40-51 |
| there is a lot to choose from | [`passing-pictures`](../cuts/passing-pictures.json) | two lanes past a still line; the cut lands on the picture under the eye | 0-60 |
| a small act has an effect | [`light-on-contact`](../cuts/light-on-contact.json) | an `add` gradient on the surface, from the frame the parts touch | 34-68 |

Try a plain cut first. If the two pictures already match, it is often the best of all.

## Make it yours

- **Draw the frame halfway.** It should show something only this product has. If it could be any product's, choose other material.
- **Anchor on a detail.** `resolution-cut` keeps the ship's funnel at one point through the cut: the near picture's `anchor` and `position` are that point.
- **Keep times in seconds in your head.** The scenes run at 60 fps. At 30 fps, halve the frames.
- **Start before the word.** Let space open 5-12 frames before a new word needs it.
- **Cover most of the distance in 4-8 frames,** settle over the next 8-16.
- **Blur what travels.** Put `"mblur":true` on whatever moves. When a pivot carries a group, put it on the pivot.
- **Swap by `span`, not by fade.** The old layer's `span` ends on the frame where the new one's begins.
- **End clean.** On the last frame of the move the effect is at rest and changes no pixel: `mosaic` at one column a pixel, blur at 0, light at opacity 0.

One of these, developed twice, carries a film. Five in a row are a showreel.

## Pace inside a line

A phrase takes about 1.2-1.8 s to read. In that time try an arrival within 0.25 s, a variation 0.25-0.55 s later, a new composition within 0.8-1.4 s, then one longer hold. Break the pattern before it is noticed. `check` holds the limits: `crowd` warns above four layers moving on their own, `text_hold` when a line leaves before it can be read, and `flash` rejects flicker.

## Lay sound on it

Put an accent on the frame of the change, or a frame or two before it. Leave some moves silent. A part can follow the music by itself, with the `music` layer's level driving a track: `"anim":{"scale":"rest -> rest*1.04 @level music 30-150Hz smooth 0.06s"}`. Use recordings whose licence covers the film, and keep the credit with the project.
