# Compatibility

nakkash reads files from desktop compositing and editing tools by their file format. This page says what works today and what is planned. Fidelity is measured against reference renders, sample by sample; nothing here is complete yet.

| Format | State |
|---|---|
| `.aep` projects | **In development.** Layers, shape modifiers, text animators, masks and mattes, many effects, expressions (baked to keys), 2.5D cameras, footage, audio. Measured on the 198-sample corpus (`v1.0.0`, macOS Apple Silicon): 135 scored (63 excluded for missing stock footage or mismatched references), 9 match their reference render on every frame over the codec floor, 7 more once settled, and 511 of 2092 frames pass (strict: 1 + 2, 283 of 2092 frames). |
| `.mogrt` templates | **In development.** Imported like `.aep`; the template's controls become the scene's slots. Templates made in an editing app import like `.prproj`, their text and colour controls bound by value ([D352](design/decisions/D352-a-control-the-project-does-not-keep-is-bound-by-its-value.md)); no original template was at hand to check that against. |
| `.prproj` projects | **In development.** Sequences with their tracks, clips, nested sequences, speed, motion, opacity, blend modes, effects shared with `.aep`, dissolves, track mattes, sound levels, texts, shapes and masks ([what is read](design/prproj-import.md)). Of 41 small open projects with an original render, 40 differ from it by less than 0.6% over the whole frame, codec loss included; the last shows an H.265 clip, which has no decoder on Linux. |
| `.fcpxml` projects | **In development.** Projects with their clips, connected clips, storylines, compound, multicam and synchronised clips, speed, transform, crop, corners, opacity, blend modes, dissolves, titles as live text, sound levels, fades and crossfades, markers ([what is read](design/fcpxml-import.md)). Title templates, effects and other transitions are not in the file; the report names them. No original render was at hand, so how close the picture comes is not known. |
| `.motn` projects, `.moti`, `.moef` and `.motr` templates | **In development.** Projects with their groups, shapes, gradients, lines, texts as live text, pictures, clones, masks and mattes, transforms, opacity, blend modes, shadows and keys; links, controls, fades and other behaviours with a closed form become keys; published parameters and places for media become slots ([what is read](design/motn-import.md)). Simulations, letters that appear one by one, filters, copies, particles and sounds are named in the report. No original render was at hand, so nothing is measured. |
| `.drfx` bundles | **In development.** Each `.setting` in them imports as it does alone, by the name of its file. |
| `.drp` projects | **In development.** The compositions of nodes on their clips import as those of a `.comp` do, one at a time by the clip's name. Their timelines are not read ([what is read](design/comp-import.md)). |
| `.comp` and `.setting` compositions of nodes | **In development.** Merges, transforms, dissolves, colours and gradients, shape tools, texts, masks, files, retiming, keys with their eases and paths import as layers, and what a macro publishes as slots ([what is read](design/comp-import.md)). One-line expressions are evaluated, scripts named; of picture effects only gain and brightness are mapped. |
| Edits back into `.aep` | **In development.** `nakkash export` patches changed values into the original project and lists what cannot go back. |
| Vector footage (`.ai`, `.pdf`, `.eps`) | **Supported**, drawn by nakkash's own renderer, including a built-in PostScript interpreter. |
| Video footage (`.mp4`, `.mov`, `.flv`) | **Supported** in H.264 (the system's decoder on macOS, a fetched library elsewhere), QuickTime Animation, Photo JPEG and, in FLV files, VP6 with or without alpha ([D313](design/decisions/D313-vp6-footage-in-flv-files-decodes-through-nihav.md)). |
| `.drp` timelines | **Planned.** Not started. |

What the import cannot do yet, it says: every import prints what it mapped, defaulted, ignored or could not support.

How fidelity is measured: [fidelity ledger](research/fidelity/README.md).
