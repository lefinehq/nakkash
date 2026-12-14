# Checks: loop seam, motion numbers, cost

- **Loop.** Every motion runs whole cycles, so the frame after the last one is frame 0 again. Frame `dur*fps`
  itself is outside the scene, so compare the last → first step against a normal step:
  - make the scene with `grain 0` (grain differs every frame) at a small size, and render PNG frames, not the mp4
    (the encoder's keyframe adds a seam-sized difference of its own):
    with `L` the last frame, `dur × fps − 1` (359 for 12 s at 30 fps),
    `nakkash render s.json --frames 0-1 --out f && nakkash render s.json --frames L-L --out f`;
  - the mean absolute difference of frame `L` → 0 should be about that of 0 → 1.
  - Measured on look 01 (480×270, grain 0, cloud 0.7, 12 s): last → first frame 0.392, against a normal step of 0.389.
  - Light rays, look r01 (480×270, grain 0, 12 s): last → first frame 1.076, against a normal step of 1.245.
  - Edge glows, look e01 (480×270, grain 0, 12 s): last → first frame 0.397, against a normal step of 0.398.
- **Motion numbers.** `diffstats.py` (change and smoothness) and `motion_stats.py` (optical flow) take mp4s; each
  explains its numbers at the top of the file. Both need OpenCV and numpy (`pip install opencv-python numpy`).
  Run them on a `grain 0` render, because grain swamps them. Measured at 480×270, 10 s:

  | setup | change per second | smoothness (1–2 = steady flow) | share > 0.5 Hz |
  |---|---|---|---|
  | look 01, `motion 0, shimmer 1` (fast wiggle only) | 0.47 | 6.10 (jitter) | 1.00 |
  | look 01, default (`motion 1, flow 0.6, cloud 0.7`) | 9.52 | 1.44 | 0.15 |
  | look r01, default | 13.82 | 2.06 | 0.24 |

- **Cost.** About 1–3 s per 1080p frame for glow and ray looks and about 1 s for edge looks, on a laptop CPU.
  Preview at 540p.
