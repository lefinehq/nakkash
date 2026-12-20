# Flag coverage: measurements (D109)

Mac, base P = `ed79f700` (the only Mac record whose ground truth exists for these changes), 2,940 frames, three conditions (one thread; production, two threads; production at 512 MiB), both phases.

## The flag build

| | |
|---|---|
| `compile --flags` of P | 389 s on 5 threads, 247,370 atoms, 0 unreadable |
| binary | 132 MB, 1,654,083 flags, 40,657 symbols that hold flags |
| each candidate | 243–419 s, 0 unreadable, no cause, no root |

Every entry flag of the PC table sits at a symbol's address.

## The gate (registered before it ran)

Ground truth: the frames whose `ours_pixels`, `coverage` or `shown_mask` differ from P's record when the change is drawn by a plain release build (full runs). Pass: every one of them selected.

| change on P | changed atoms | reached flagged names | changed frames | missed |
|---|---|---|---|---|
| #349 (motion blur across jumps) | 145 | 134 | 1 | 0 |
| replay box-first-baseline | 21 | 21 | 240 | 0 |
| replay color-overlay-style | 54 | 51 | 69 | 0 |
| replay glow-luma-709 | 6 | 6 | 147 | 0 |

0 missed of 457. The 1,146 base jobs of those frames (382 frames × 3 conditions) drew every frame equal to P's record, bit for bit.

## Cost

One job is one fresh process drawing one frame from its record (as `cover` runs it), at a load of about 23:

| condition | wall s | core s |
|---|---|---|
| one thread | 2.53 | 1.93 |
| production | 1.79 | 2.10 |
| production at 512 MiB | 1.88 | 2.20 |

## The whole base, and the selections

All 8,820 base jobs (2,940 frames × 3 conditions) drew their frame equal to P's record, bit for bit, and exited 0. The ten changes on P, frames selected of 2,940 (both phases; the draw phase alone in brackets), against the counters' compiled selection (D106) of the same change:

| change on P | changed frames | flags select | counters select |
|---|---|---|---|
| #349 | 1 | 2,940 (2,940) | plain by rule |
| #346 | 0 | 2,940 (2,940) | 2,940 |
| #359 | 0 | 0 (0) | 0 |
| #365 | 0 | 2,940 (2,940) | 2,940 |
| box-first-baseline | 240 | 2,940 (2,940) | 2,940 |
| color-overlay-style | 69 | 2,940 (2,793) | 2,940 |
| glow-luma-709 | 147 | 870 (870) | 1,043 |
| box-runs | 0 | 2,940 (2,940) | 1,080 |
| effect-regions | 0 | 2,793 (2,792) | 1,791 |
| glow-without-light | 0 | 2,793 (2,792) | 1,079 |

No changed frame is missed. Over the nine changes both judge, flags select 21,156 frames and counters 14,753. Where flags select more, the changed callees were inlined into code every drawing frame runs (`Painter::draw_pixels`, `Reads::drawn`, the drop of `Painter`, rayon's bridges with their closures): the spread D106 avoids by comparing unoptimised code.

## Cost per pin

| | counters | flags |
|---|---|---|
| frame jobs, core-s (user + sys) | 333,488 (ed79f700) | 11,159 |
| ratio | 1 | 1/30 |
| on 8 cores, ideal | 11.6 h | 23 min |
| the base's build | one counter build | one flag build, 389 s on 5 threads |
| each candidate's build | `compile`, 67–95 s | `compile --flags`, 243–419 s |

Measured here: 70 min of wall on 5 threads, beside other jobs (load about 20). The normal record of the same base costs 2,885 core-s, so the flag coverage is 3.9× a record.

**Inside the record run:** not taken. A record draws one condition, and frames drawn side by side in one process share the process's flags, so it gives no frame's own set; the three conditions still need their jobs.

## End to end through the evaluator (base `f925c96f`)

The measurements above ran the flag jobs with a throwaway driver. The first `nakkash-eval cover --flags` of a whole record (Mac, base `f925c96f`, development after the flag runtime merged, 198 samples) stopped at its first job (m561, frame 0): the frame matched the record's identities and hashes in all three conditions, but its draws named an unidentified build (`commit: null`) rather than the record's. A flag build is compiled through the recipe's wrapper, which gives every compilation one value for the variables that name the build, so the binary can never name its commit; the frame check compared the build names and refused. The coverage now ties the binary to the base tree through the build's compiled file (D109, "The flag build is tied to the base tree by its compiled file").

With that fix, `cover --flags` of the same record ran all 8,793 jobs (2,931 frames × 3 conditions); every one drew its frame equal to the record, bit for bit. Cost: 11,155 core-s (5,625 s of wall on up to 5 threads, beside other jobs).

### Plans come from the candidate's plain build

`select` reads the candidate's plans (`fidelity --prepare`) and accepts only plans made by a build of the candidate tree as it is now. A flag build names no commit, for the same reason as above, so its plans name none and `select` refuses them ("prepared by a build of another tree than the candidate"). That check is right. Plans are prepared by the candidate's plain release build, which names its commit, as `run` already does with `--candidate-bin`. The flag build serves only for its compiled file (`--compiled`). The first pass of the mutation gate below prepared its plans with each mutant's flag build. All 25 selections were refused, and none were read.

## The mutation gate (base `f925c96f`, registered before it ran)

**Candidates.** 25 trees on `f925c96f`:
- m00 is the base itself, as a control.
- m01–m24 each change one line of the engine: blending, masks, text animators, time, transforms or effects. Each change is a constant, a comparison, an off-by-one, a sign, a table value or a dropped branch.

The mutations were written before any run.

**Ground truth.** Each mutant's flag build drew a full record of the 198 samples (2,931 frames), compared frame by frame with the base record. A frame is changed when its `ours_pixels`, `coverage` or `shown_mask` differs, as in the gate above. The control, m00, drew all 2,931 frames equal to the base record, including each frame's measure.

**Pass:** every changed frame is selected.

| mutant | kind | changed atoms | changed frames | selected (draw phase) | missed | selected, unchanged |
|---|---|---|---|---|---|---|
| m00 | control | 0 | 0 | 0 (0) | 0 | 0 |
| m01 | blend, constant | 2 | 75 | 91 (91) | 0 | 16 |
| m02 | blend, constant | 1 | 11 | 11 (11) | 0 | 0 |
| m03 | blend, comparison | 1 | 0 | 2,164 (2,164) | 0 | 2,164 |
| m04 | mask, constant | 1 | 29 | 492 (492) | 0 | 463 |
| m05 | mask, off-by-one | 1 | 18 | 41 (41) | 0 | 23 |
| m06 | mask, comparison | 1 | 0 | 0 (0) | 0 | 0 |
| m07 | text, off-by-one | 1 | 0 | 0 (0) | 0 | 0 |
| m08 | text, constant | 1 | 456 | 2,931 (526) | 0 | 2,475 |
| m09 | text, comparison | 1 | 7 | 2,931 (7) | 0 | 2,924 |
| m10 | time, comparison | 1 | 0 | 2,931 (1) | 0 | 2,931 |
| m11 | time, comparison | 3 | 0 | 2,931 (0) | 0 | 2,931 |
| m12 | time, constant | 2 | 93 | 2,931 (135) | 0 | 2,838 |
| m13 | transform, sign | 1 | 71 | 833 (78) | 0 | 762 |
| m14 | transform, sign | 1 | 19 | 327 (327) | 0 | 308 |
| m15 | effects, constant | 1 | 19 | 731 (731) | 0 | 712 |
| m16 | effects, constant | 3 | 153 | 937 (937) | 0 | 784 |
| m17 | effects, constant | 1 | 16 | 143 (143) | 0 | 127 |
| m18 | effects, table value | 10 | 216 | 461 (461) | 0 | 245 |
| m19 | effects, comparison | 1 | 0 | 16 (16) | 0 | 16 |
| m20 | effects, constant | 1 | 686 | 863 (863) | 0 | 177 |
| m21 | blend, constant | 1 | 0 | 648 (648) | 0 | 648 |
| m22 | time, constant | 1 | 0 | 2,625 (0) | 0 | 2,625 |
| m23 | effects, dropped branch | 1 | 5 | 1,556 (1,556) | 0 | 1,551 |
| m24 | effects, constant | 2 | 51 | 174 (174) | 0 | 123 |
| **all** | | | **1,925** | **26,768 (9,402)** | **0** | **24,843** |

The same gate held for the three real changes, each with its own full ground-truth record by its plain release build:

| change on `f925c96f` | changed atoms | changed frames | selected (draw phase) | missed |
|---|---|---|---|---|
| #398 | 7 | 11 | 68 (68) | 0 |
| #400 | 2 | 0 | 0 (0) | 0 |
| #401 | 18 | 206 | 2,931 (767) | 0 |

**Result: 0 missed of 2,142 changed frames, over 28 candidates.** The draw-phase policy alone also missed none.

**Frames whose measure moved without their output.** In 229 frames (6 mutants), only the measure against the reference differed (`diff`); the frame's own output did not. In #401 there were 41 such frames. Of these 229, 80 were not selected (m14 14, m15 1, m18 29, m20 36). They are not misses. The `union` window is everything the sample draws in any of its frames, so a change to some frames moves every frame's union error. A ledger run measures every frame again when it assembles, drawn or reused (`diff_recorded`: masks of all frames first, then each frame's measure).

This was checked on two selective runs by each mutant's plain build:
- m14 drew 327 frames and reused the rest;
- m20 drew 863 frames and reused the rest.

In both, all 2,931 assembled frames equal the mutant's full record: own output and measure, union included. Against the base record, the same runs differ in exactly the truth's frames: 35 for m14 and 748 for m20.

**Where flags select more.** Nine candidates change no frame (m00 among them), and they select between 0 and 2,931 frames.

Six mutants select every frame or nearly every frame: m08–m12 select all 2,931, and m22 selects 2,625. Their changed atoms are scene evaluation:
- `node_state`;
- `Track::sample`;
- `Ease::sample`, inlined into its callers.

Every frame's process runs these when it opens its sample. The run's policy (`whole`, ruling G1) therefore takes every frame. The draw phase alone takes 0–526 of them, and it missed nothing here.

The rest of the over-selection is the inlining spread noted above:
- m03: `BlendMode::lay`;
- m23: the fill effect;
- m21: compositing.

**Cost of a candidate** (core-s = user + sys, 5 threads):

| step | core-s | wall s (median) |
|---|---|---|
| `compile --flags` | 119–237, median 146 | 268 |
| plain release build (compiler cache) | 19–130, median 20 | 17 |
| `fidelity --prepare`, 198 samples | 54–66, median 55 | 78 |
| drawing the selected frames, pro rata to the base record's 3,298 core-s for 2,931 frames | 0–3,298; 30,119 for all 25 | |

The 25 selections redraw 36.5 % of their frames, 26,768 of 73,275. Full records of the same 25 candidates would cost 82,448 core-s. The flag coverage of the pin costs 11,155 core-s, once per pin; the counters' cost 333,488.

**Selective runs may rely on flag coverage**, with plans prepared by the candidate's plain build.
