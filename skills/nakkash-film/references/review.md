# Review

Judge the film from what was rendered, never from the scene file.

## The pace pass, on the rough cut

1. Render one frame every half second onto a sheet. For a 20 s film at 60 fps:

   ```sh
   nakkash render film.json --frames $(seq -s, 0 30 1199 | sed 's/,$//') --sheet pace.png --columns 8 --tile-width 240
   ```

2. Mark each run of three tiles or more that look alike. That is 1.5 s in which nothing new was said.
3. Mark each stretch of more than 5 s on one layout, even when its parts move. Go closer, go to the whole, or show the case in another form.
4. For each run, decide: the viewer is still reading (keep it), a chosen rest (keep it), or a wait. End a wait with a cut, start the next event under the line, or show a second consequence.
5. Render the weakest and the strongest passage and watch them one after the other: `nakkash render film.json --frames 480-720 --scale 0.5 --out weak.mp4`.

A drift, grain or a pulsing background makes frames differ and says nothing.

## The hard cuts, frame by frame

```sh
nakkash render film.json --frames 300-323 --sheet cut.png --columns 6
```

Look for the last clear frame of the old picture, the most hidden frame, and the first frame in which the new one can be read. Check that the detail the eye follows does not jump, that no piece of the old picture stays behind, that no frame is left empty, and that nothing touches or crosses the words, not even for three frames.

## Five questions

- **Muted, at phone width:** what is it for, and what changed? Ask someone, or an agent given only the sheet, who has not read the brief.
- **Headline hidden:** can the change still be named?
- **Name swapped:** would the film still work for another product? Then the sentence or the central move is not specific.
- **First two seconds:** would this audience recognise its own trouble?
- **Last two seconds:** does it answer the opening, is the mark whole, still and centred, and does the sound end by itself?

## When something is weak

| It feels | Look at | Do |
|---|---|---|
| slow, though much moves | is the camera the only thing acting? | lock it and move the words, the masks or the state that proves the claim |
| like slides | does each part end before the next begins? | start the next preparation under the line being read |
| like a template | do the effects leave anything behind? | make the changed thing useful in the next shot, or cut the effect |
| busy | what should be looked at? | hold the line still, move one group, let the rest go |
| cheap | do edges, shadows and light agree? | drop the glow and the blur, fix the drawing, then add one light |
| finished too early | does the second half add evidence? | show the harder case there, or end sooner |

## The export

Run `nakkash check film.json`, render with `--quality precise`, and watch the file itself. Check its length, that seeking works, and that the sound neither starts late nor clips; `nakkash render film.json --out mix.wav` says when the mix goes over full scale. Fix, render and look again at every place you changed.
