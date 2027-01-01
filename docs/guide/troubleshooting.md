Status: Accepted · 2026-12-19

# Troubleshooting

What to do when a command fails or a render is not what you expected. Most answers start with the exit code and the message: a failure says what is wrong and, where it can, the place in the scene and the form that was expected.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | The command did what it was asked. |
| 1 | A check failed: for example `check` found something broken, `edit` broke something, or a variant of `batch` was refused or failed. |
| 2 | The input is unusable: a file, a time or an edit line that could not be read or is not valid, or a file `skill install` would write over without `--force`. |

## Reading an error

```text
error: card.rect: `300xx` is not a valid rectangle; expected `<width>x<height> [r<radius>]`, e.g. `300x400 r24`
```

After `error:`, the part before the next colon is where the problem is: the layer `card`, its key `rect`. Then what is wrong, then what the key accepts, with an example. Fix the value, or apply the `fix:` or `edit:` a check line gives with `nakkash edit`.

## `check` finds problems in a scene I did not write

A template may be broken or far past a reference before anyone edits it. Check your version against it, and only what your edits added is printed, measurements too, after a `KNOWN` line counting what was left out:

```sh
nakkash check my-scene.json --baseline template.json
```

`edit` reports the same way against the scene before the edit, so it exits 1 only when the edit broke something ([Edits and checks](../design/edits-and-checks.md)).

## A font is missing

A font the scene does not have is an error that lists the faces there are. Either add the font's file or folder to the scene's `fonts`, or let nakkash find it:

```sh
nakkash fonts fetch my-scene.json
```

This pins each face to an exact file in a lock beside the scene and downloads the files into the font cache (`$NAKKASH_CACHE`, or the platform's cache folder). A face the lock names but the cache lacks is an error that names `nakkash fonts fetch` ([Scene format](../design/scene-format.md#fonts-and-assets)).

The fetch looks for a face the way a render does: `IBM Plex Mono 56 500` by family and weight, `IBMPlexMono-Medium 56` by PostScript name. When a family has no face at the weight or slant asked for, it prints what the family has:

```text
  not found: IBM Plex Mono 800: <release>: unknown font `IBM Plex Mono 800 Normal`: `IBM Plex Mono` has no upright face of weight 800; expected one of its faces: IBMPlexMono-Thin 100, IBMPlexMono-ExtraLight 200, …, IBMPlexMono-Bold 700, IBMPlexMono-ThinItalic 100 italic, …
```

Change the weight in `font` to one listed, or name a listed face by its PostScript name. A variable font's faces are its named instances; a weight between two of them is not a face.

## The codec I asked for is not there

`--codec` accepts only the codecs the build has on its platform: `h264`, `hevc` and `prores` on macOS; `h264` on Linux and Windows once `nakkash codecs fetch` has downloaded the pinned OpenH264 library ([D184](../design/decisions/D184-h-264-on-linux-from-a-fetched-library.md), check with `nakkash codecs list`); and `av1` everywhere. Without `--codec`, a render picks H.264 when available and AV1 otherwise. ProRes keeps alpha and is written in a `.mov` file ([Install](install.md#what-each-platform-encodes)).

## Sound is refused in an MP4 file

MP4 takes AAC sound from the system's encoder, which nakkash uses on macOS today. Where there is none, a scene with sound is refused in MP4. On Linux and Windows, run `nakkash codecs fetch` once, then write a `.mov` file; or write the sound alone as `.wav` ([Rendering](../design/rendering.md)).

## A render takes too much memory, or the machine is busy

Each thread holds the frame it draws, so fewer threads take less memory:

```sh
nakkash render scene.json --threads 4 --out film.mp4
```

`--mem-mib N` holds what a render keeps to N MiB; over it, frames are drawn one at a time, with the same pixels. `--stats` prints what a command cost at the end: time, peak memory and how the budget was held. `nakkash --help` lists these options.

## Gradients show steps

A dim gradient rounded to 8 bits can show bands. `render --dither` rounds the float canvas through an ordered dither, so the steps disappear. It is off by default, as it moves every such frame by up to a level.

## A colour overlay finish is not drawn

A layer's `shadow` ([D171](../design/decisions/D171-layer-finish-shadows-render-where-the-layer-lands.md)), `outer-glow`, `inset-shadow`, `inner-glow` and `outline` finishes ([D226](../design/decisions/D226-outline-inner-shadow-and-glow-finishes.md)), `bevel-emboss` and `gradient-overlay` finishes ([D278](../design/decisions/D278-layer-styles-outer-glow-bevel-emboss-and-gradient-overlay-land-as-finishes.md)), and an `overlay` laid by `normal` ([D112](../design/decisions/D112-a-colour-overlay-laid-by-normal-is-drawn-as-its-layer-last.md)), are drawn. An `overlay` laid by any other blend mode is read and kept, but not drawn yet: a session notes it once when it opens, naming the affected layers ([D99](../design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md)).

## `nakkash ml` is not a command

The learned-model commands are behind the CLI's `ml` feature, which the default build leaves off. Build with `--features ml` ([Install](install.md#optional-learned-models)).

## Seeing what happened

`--log debug` writes the engine's log to stderr, and `--log-format json` writes one JSON object a line, for machines. `NAKKASH_LOG` picks levels by module, such as `NAKKASH_LOG=nakkash_query=debug`. `--timings` prints each step's time at the end.

## Still stuck

Open an issue with the scene, the command and its output. For an imported project whose frames do not match, the project itself is the most useful report there is ([Contributing](../../CONTRIBUTING.md)).
