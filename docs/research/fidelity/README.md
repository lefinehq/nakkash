Status: Living · 2026-12-19

# Fidelity ledger

`ledger.json` holds the recorded numbers of every local sample: what its import could not support, how its text lies against the layout the project stored, and how its frames compare with its reference render, over all frames and from when it has settled. Samples are known by id only; the projects, references and fonts stay local (see the [hardening plan](../../plans/2026-11-14-hardening.md#h2-fidelity-ledger)).

```text
nakkash fidelity samples/manifest.json --ledger docs/research/fidelity/ledger.json
```

prints each sample's numbers and what moved since the ledger, and exits 1 when a number got worse. A pull request that changes fidelity runs it with `--write` and commits the ledger, so its review shows the change as numbers. Moves under 0.0001 are noise and do not count.

The manifest is a JSON file, with paths relative to it:

```json
{"samples":[
 {"id":"s740","project":"projects/740.aep","fonts":["fonts/lato"],"reference":"refs/s740",
  "fps":59.94005994,"ignore":["black-solid-1","image-placeholder"],"settled":3.0,
  "floor":"refs/s740/floor.json"}
]}
```

- `fonts` lists font folders, files or locks. A lock (`nakkash import --fetch-fonts` writes one) needs its files in the font cache. A font the project names by another name of a face given here is that face ([D61](../../design/decisions/D061-a-font-is-found-by-the-names-its-face-gives-itself.md)) and is not counted. A font not given is set in a substitute ([D40](../../design/decisions/D040-missing-fonts-are-substituted-at-import.md)), and each use counts as unsupported, so the gap stays measured.
- `reference` is a folder of PNG frames. Decode an untagged HD video as BT.709 limited range ([why](../2026-11-14-fidelity-first-sample.md#reading-a-reference-correctly)). Take exact frames of the video: every k-th one (`select=not(mod(n\,k))`), with `fps` the video's rate over k, such as 23.976/12. ffmpeg's `fps` filter keeps the last frame of each slot, so at 2 a second from 25 its frame for 0.5 s shows 0.74 s; on the local corpus, references taken that way made every entrance fail.
- `ignore` leaves out layers the reference fills with footage we do not have.
- `settled` is when the entrance is over, so the layout's own error is not hidden by the motion's.
- `comp` picks the composition, `start` the scene time of the first reference frame.
- `floor` names the sample's floor file: the codec floor of each reference frame, by file name, `{"frames":{"f0001.png":0.0128},"errors":{"f0001.png":0.0021}}` ([D69](../../design/decisions/D069-a-reference-frame-passes-over-its-codec-floor.md)). Other keys of the file record how it was measured and are not read. Floors that miss a reference frame, or name one the reference lacks, were measured for other frames, and the sample is not measured. See [Codec floors](#codec-floors).
- `bg` is the background the reference shows where nothing covers it, when it is not the project's, as a scene's `bg` takes a colour, such as `"#000000"`. Some references show the composition's background colour, others pure black, and no project data tells them apart (versions, bit depth, renderer, nesting and render queues all overlap), so it is a property of how the reference was rendered, and it stays in the measurement: the sample's imported scene is measured over that colour, while the import and the engine do not change. `nakkash fidelity` says so under the sample and in the score, and the ledger records the colour (`bg`); comparing with a ledger measured over another background names the sample, since its numbers moved with the background, not with how nakkash draws.
- `excluded` says why a sample cannot pass however well nakkash draws it, such as a reference rendered from other footage than the project names. It is still measured, so a change to it shows in the ledger, but it is left out of the score.

## The score

A sample passes when every compared frame passes the fidelity limit of [Quality](../../design/quality.md#fidelity): no more than 1% of its content past 0.016 per channel (`DiffOptions::PASSING`, `Error::passes`), over the frame's codec floor when the sample gives one: its failing share at most its floor plus 1% and its mean content error at most its error floor plus 0.004 (`Error::passes_over`, `Floor`, `Rule::Floor`, [D69](../../design/decisions/D069-a-reference-frame-passes-over-its-codec-floor.md)). The score is printed under that rule first and under the strict rule, 1% whatever the floor, second (`Rule::Strict`). Each window counts its frames passing strictly (`frames_passing`) and over their floors (`frames_passing_floor`), both higher-is-better in the ledger, records its mean floor and mean error floor (`floor`, `error_floor`, not compared: it is what the reference allows, not how well nakkash draws), and counts its empty ones (`frames_empty`): frames where the scene draws nothing and the reference is its background. Those pass without showing anything, so a window passes only when one of its frames has content, and a window with no frame never does. Means can fall a long way without a sample passing, so `nakkash fidelity` ends with the score, sample by sample (`Scoreboard`, `Verdict`):

```text
score: 9 of 135 pass every frame, 7 more once settled, 511 of 2092 frames pass, over the codec floor (135 with a floor, 63 excluded, 0 not yet scored)
strict: 1 of 135 pass every frame, 2 more once settled, 283 of 2092 frames pass
  pass (9): m560 m562 m571 m573 m649 m650 m759 m768 m783
  pass once settled (7): m561 m563 m564 m572 m575 m740 m749
  fail with nothing unsupported (64): m543 m551 m552 m556 m557 m558 m559 m565 m567 m570 …
  fail with one gap (16):
    missing fonts, substituted (`BebasNeueBold → BebasNeue-Regular`) (2): m752 m805
    …
  fail with more gaps: 39
```

That is the local 198-sample corpus measured on macOS Apple Silicon for `v1.0.0` (2026-12-19), with codec floors measured per frame. On Colab Linux L4 (`feat/effects-wave1` commit `e671cd28`, with OpenH264 decoding via D225), 112 samples are scored (29 samples referencing macOS-only system fonts are not measured on Linux, and 57 are excluded): `4` pass every frame, `4` more once settled, `363` of `1723` frames pass over the codec floor (strict: `1 + 1`, `222` of `1723` frames). Note: `ledger.json` in this folder still holds the initial 5-sample snapshot until the updated `v1.0.0` ledger JSON is copied in.

- **score** counts under the floor rule, **strict** under 1% whatever the floor; the lists below them are the floor rule's.
- **pass**: every frame passes. **pass once settled**: every frame from `settled` passes, but not all of the entrance.
- **fail with nothing unsupported**: the import named no gap, so something is drawn wrong or lost without a word. These come first: each is a bug, not a missing feature.
- **fail with one gap**: one feature away from the limit, grouped by that feature, the one blocking the most first. Closing it is the quickest way to move the score.

## Codec floors

The local corpus's references are frames of x264 encodes (CRF 23; x264 writes its settings into each stream). A render identical to the original's still fails some of their pixels, more where a frame is detailed or moving, so under the strict rule a sample drawn right can fail on the encode alone. The floor of a reference frame is that share, measured on our own render ([D69](../../design/decisions/D069-a-reference-frame-passes-over-its-codec-floor.md)):

1. draw the scene `nakkash fidelity` measures, at every frame of the preview the references were taken from, each preview frame showing the nearest scene frame;
2. encode those frames with the preview's own x264 settings, read from its stream, at its size and frame rate, as BT.709 limited range;
3. decode the reference frames from it as the references were decoded;
4. compare each with the scene at the frame it shows (`nakkash diff`): its failing share over the content is the frame's floor, and its mean content error the frame's error floor (`errors` in the floor file).

A frame passes over its floor when both hold: its failing share is at most its floor plus 1%, and its mean content error at most its error floor plus 0.004 (`DiffOptions::ERROR_MARGIN`). The margin is the smallest that keeps the samples drawn right passing (m759, m650, m562 and m783 lie at most 0.0038 above their error floors); twice it would also pass m560, m573, m752 and m806. A floor file without `errors` holds the failing share alone.

Our encode is compared with our render, not with the reference: compared with the reference, the two encodes' losses would add up. The settings read back from our encode must equal the preview's, or the floor is not written. The floor depends on the build that drew it, so the floor file records it, with the reference, the settings and the scene it was measured from, and the tooling measures a sample again only when one of them changed. The encoder is not the one the previews were made with (x264 core 165 here, 161 there), so a floor is an estimate.

On the local corpus on 2026-11-17, the 140 scored samples' mean floors have a median of 6.22%; 72 are above 5% and 19 above 25%, up to 79.98% (m806); their mean error floors have a median of 0.0059. The floor is high where the content is small, saturated colour, such as yellow-green text on black (m567, 42.08%: on the failing pixels of one frame our encode errs 3.4 levels in luma but 14 in the worst channel, the chroma halved by 4:2:0), or photographic (m806). There the failing share says little either way, which is why the mean error is held to its own floor: m806, a photograph, fails on 78.2% against a floor of 80.0% but errs 0.0618 against 0.0538, and passes 2 of its 14 frames instead of all.

The tooling lives with the corpus, outside the repository: nakkash reads floors and does not encode them.

## The windows

Each frame's error is measured over three sets of pixels ([D42](../../design/decisions/D042-fidelity-is-headlined-over-the-reference-content.md)):

- **`content`**, the headline: where the scene draws, and where the reference differs from the scene's background by more than the tolerance (0.016 per channel). Content the scene fails to draw is measured here, and fails. Where an ignored layer draws and nothing else does, the reference is left out, as the layer is.
- **`drawn`**: where the scene draws in that frame. Low `drawn` with high `content` means content is missing, not misdrawn.
- **`union`**: everything the scene draws in any compared frame, so an element that arrives late counts.

Before `content`, a scene that drew nothing in its settled frames scored a perfect 0: in the local corpus of 198 templates, 31 of 39 passing samples passed only that way. The four samples below all ignore a full-frame layer the reference fills, so for them `content` equals `drawn`.

## The samples

| Sample | Unsupported | Text within | Settled, failing over the content | Biggest gap |
|---|---|---|---|---|
| s740 | 10 expressions | 2 of 3 (worst 0.59 px) | 3.6% | expressions (the first 2 s) |
| s737 | 15 expressions | 2 of 5 | 97.6% | expressions: the title's colours come from colour controls through expressions, and two elements are timed by them |
| s553 | 9 expressions, 3 masks, 2 strokes, time remapping, a text selector | 1 of 4 (worst 15 px) | 93.4% | masks, and the centring of tracked text (B3); glyphs and widths match exactly with Montserrat 7.200 |
| s611 | 6 expressions, audio spectrum, mirror, drop shadow, an adjustment layer | 1 of 1 | 100% | the audio-driven spectrum and the effects; the text matches exactly |
| s562 | stars, zigzag, drop shadows, motion blur, footage it cannot read (the logo) | 0 of 1 (a substituted font) | 0.27% | the logo and the stars; its lines draw on with trims (9), which took it from 69.6% to 4.2% failing over all frames |

**A correction.** The first version of this page blamed s737's numbers on its track mattes, saying their layers drew as plain white. That was wrong. The white was the full-frame solid the manifest ignores. Since mattes are supported (track mattes plan), s737's title shows in the right shape and place. But it is white where the reference's is black: its colour comes from a colour control through an expression. s737 now measures expressions more than anything else.
