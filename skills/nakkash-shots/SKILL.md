---
name: nakkash-shots
description: Twenty-two ready nakkash scenes for common film shots - camera moves, interface moments, type, openings and closes - to copy into a film and fill with a real product. Use when a film needs a crane shot, a snap zoom, a cursor demo, a before and after, a typed line, a logo close or a similar known shot.
license: Apache-2.0
---

# Ready shots

Each file in `shots/` is one 2.6-4.3 s scene, 1920x1080 at 60 fps, that shows one technique, passes `nakkash check` and needs no media. **Use two or three in one film at most.** More reads as a showreel. Each has its own look: give the ones you take your film's colours and type.

## Pick one

Say what the viewer must understand, then find it under "Says". If no row fits, draw your own shot. Look before you copy:

```sh
nakkash render shots/snap-zoom.json --frames 36-72 --sheet snap.png --columns 6
nakkash slots shots/snap-zoom.json
```

`labels` mark the moments that matter; cut and place sounds on them.

|Shot|Says|Use for|Replace|Trap|
|---|---|---|---|---|
|`crane-rise`|this is part of something big|opening on a detail|`row`, `board`|start on a line worth reading|
|`snap-zoom`|look here, now|one alert among many|`card`, `garden`|once per film|
|`tilt-up`|the plan stands up|a schedule or page|`timetable`|text waits until it is upright|
|`side-glide`|there is a lot, and this one|libraries, catalogues|art in `bay`|the wall must fill the frame|
|`layers-apart`|this is what it is made of|explaining a screen|the four compositions|four layers at most|
|`cursor-tour`|three steps, one result|a short demo|`panel`|the cursor lands before anything changes|
|`rows-land`|everything is in place|checklists, orders|`item`|shadows land with their rows|
|`thumb-slide`|one choice changes the answer|modes, plans|words, drawing|change the whole ground|
|`filter-to-one`|it finds the one|search|swatches, typed keys|only true matches stay|
|`theme-sweep`|same page, new light|themes, brands|`page`|both sides share one layout|
|`row-to-card`|the list becomes the plan|drag, planning|`bed`, rows|one flight at a time|
|`before-after`|see the difference|redesigns, repairs|`plan`, `built`|line both pictures up exactly|
|`word-slot`|it does all of these|a list of uses|words, pill widths|measure each word's width|
|`retype`|a vague promise made exact|a claim|the text keys|edit keys letter by letter|
|`title-to-label`|here is what is inside|chapter openings|title, lines, drawing|the title never leaves|
|`read-along`|it hears every word|voice, captions|line, word times|time words to the real voice|
|`letter-window`|the name holds a world|titles|`picture`, word|move the zoom point into a stem|
|`card-fan`|many kinds, one for you|collections|`packet`|the chosen card is drawn last|
|`tape-stop`|it settles on your number|one figure|`tape`|the only number in the shot|
|`strip-away`|all that work was for this|closing a demo|`canvas`, `bar`|the button becomes the ground|
|`gather`|all of this is one thing|naming the product|six drawings|keep the middle empty|
|`lockup`|this is who made it|the last shot|mark, name, line|the mark lands before the name|

## Fill it

- Words and colours are `slots`. Pictures are layers or compositions, named under "Replace"; put your screens there at the same size, as `image` or `video` layers or drawn.
- The names and numbers inside are invented sample data. Take none into a film.
- Longer words need room: draw a frame after every change and look at it; `nakkash check --measure=overlap,offscreen` tells which texts now meet or leave the frame.
- Keep the timing of the main move. Change the hold after it.

## Put it in a film

```sh
npm install @nakkash/sdk     # once in the project; needs Node 22.18 or newer, or Bun
node place.ts film.json crane-rise --at 3s --set title="Friday's bake"
```

`place.ts` is in this skill's folder. It adds the shot to `film.json` as one composition with its own slots (`$crane-rise-title`), so shots never clash, then runs `nakkash check`. `--as` names it, to use one twice. In a `film.ts`, before `runCli(film)`:

```ts
const film = scene.toJSON();
placeShot(film, "crane-rise", { at: "open", set: { title: "Friday's bake" } });
```

If this skill is installed outside the project, run `npm install --prefix <its folder> @nakkash/sdk`.

End on the shot's last picture and begin the next from its place, shape or colour. The `nakkash-film` skill has the cuts for that.

## Where this comes from

The techniques and timings were learned from video-shotcraft by Wei Yihao, under Apache-2.0 ([LICENSE.txt](LICENSE.txt)); every scene was newly written for nakkash.
