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
