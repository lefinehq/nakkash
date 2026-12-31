Status: Draft · 2026-12-27

# Draft folder export

`nakkash export scene.json --draft --out Card` writes a scene as a new project folder for a video editor that keeps its projects as `draft_info.json` and the media beside it ([D495](decisions/D495-a-scene-is-written-as-a-draft-folder.md)). Any scene goes, also one imported from another format. Texts can be typed over there, pictures, videos and sounds are their own files, and motion is keys. What cannot go over is listed:

```text
$ nakkash export scene.json --draft --out Card
exported `scene.json`
  photo: picture, 2 keys
  title: text, 4 keys
  not carried over:
    title: its effects: gaussian-blur
  wrote Card
```

The folder goes into the editor's own projects folder, whole. `--draw title,card/logo` draws layers instead: they then look as in the scene and cannot be edited. `--json` prints the report as data. An existing folder is never written over.

## What becomes of each part

| Part of the scene | In the draft |
|---|---|
| Size, frame rate, length | The same |
| Background | A picture on the main track, as long as the scene: that track closes any gap between its clips |
| Text | A text with its fonts, colours, sizes, outline, alignment, spacing and lines. Words that change are texts one after another |
| Image | Its own PNG or JPEG file, cropped as the scene crops it. Other formats, and an image with a mask, are drawn once |
| Video | Its own file, from the same moment at the same speed, silent as in a scene. A mask that is a hard box becomes its crop; a box with round or soft edges or an ellipse a mask |
| Sound | Its own file, trimmed, at its speed, its gain as keys |
| Shape that keeps its form | One clear picture that moves by keys |
| Any other layer: effects, 3D, shapes that change | A clear clip of the whole canvas, in a codec only macOS writes; elsewhere it is listed as left out. If it never changes, one picture |
| Composition | Its layers, where nothing is done to it as one picture; otherwise as any other layer |
| Dissolve | Keys of opacity, as in the scene |
| Null, bone, camera, light | Nothing: what they do is in the motion of the layers |
| Filter, adjusting layer | Nothing: listed |

A text and a video stay what they are also when they lose something by it, such as an effect. The report says what, and `--draw` is the other choice.

**Motion.** A layer's own keys, its parents', its expressions and springs all move it at once, so its place is read at every frame and fitted with as few keys as pass every frame within a quarter of a px of the canvas (opacity within 0.002, gain within 0.005). A span between two keys is a line or one cubic curve.

## What the format needs

There is no public description of the format. The facts below come from project files people published and from the notes of several independent open projects; no code was taken from any of them. **Seen** means at least two of them agree, or one shows it on frames of the editor. **Not sure** means nobody showed it.

| Fact | How sure |
|---|---|
| A draft is refused without `version`, `new_version` and a platform that belong together. The export writes one of the earliest pairs known, so a later editor reads it as a project of its past | Seen |
| macOS reads `draft_info.json`, Windows `draft_content.json` | Seen |
| The editor may read only its own folders, so media and fonts are copied into the draft, at paths that start with a placeholder for the folder | Seen for media, not sure for fonts |
| Times are whole µs, cut and not rounded | Seen |
| A place is in halves of the canvas from its middle, up is positive. A scale of 1 is as large as fits the canvas. A mirror comes before the turn | Seen |
| The keys of a clip stand at times of its file, those of a text at times from its start | Seen |
| A curve between two keys is a cubic one, its handles stored in µs and in value | Seen |
| The size of a text follows the height of its font's line, not its em ([D496](decisions/D496-a-draft-measures-a-text-by-its-line.md)) | Measured, on portrait and landscape frames |
| Texts are above every picture | Seen |
| Letter spacing and the space between lines are shares of the height of the font's line. No spacing follows the last letter | Measured in the editor |
| How round the corners of a box mask are: a share of half its shorter side | Measured in the editor, at three sizes |
| Where the colours of a text change after an emoji: UTF-16 units or characters | Sources disagree; UTF-16 is written |
| Keys of opacity: `KFTypeAlpha` moves pictures and does nothing to a text, whose own are `KFTypeGlobalAlpha`. One that rests is `global_alpha` of the text's material. The opacity of a text's clip is not read | Seen in the editor |
| A sound of one channel plays 3 dB down on each of two speakers | Measured in the editor; written 3 dB up |
| A mask shows without the editor's own file for its form: the editor fetches it | Seen in the editor for a round one |
| The colours of a clip with alpha are read as already times their alpha | Seen in the editor, on a blurred edge |

What rests on something not sure is under "to look at in the draft" in the report where a scene uses it.

Eight drafts were opened in version 10.1.0 of the editor on macOS, exported there, and every frame was held against nakkash's own:

- Videos, trimmed, sped up, cropped and in a round mask: no px of 180 frames differs by more than 40 of 255 levels. Boxes with round corners stand to the px, and differ only along their arcs.
- Pictures that move, turn, grow and fade, and drawn clips with soft edges, match as well. Sounds are as loud, to 0.1 dB.
- Texts stand where they should, their height within 1 px, fade as in the scene, and can be typed over and restyled there. Their width is up to 1 % off: the editor sets some pairs of letters differently.
- One export of the eight was two frames short at its end. The next export of that scene was whole.
