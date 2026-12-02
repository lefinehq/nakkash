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
