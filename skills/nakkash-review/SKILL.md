---
name: nakkash-review
description: >-
  Objective 3-Gate motion director audit for Nakkash JSON scenes and rendered
  MP4 videos: Gate 1 engine contract (`nakkash check`), Gate 2 objective pixel
  integrity (zero dead frames, WCAG flash safety, neutral tempo telemetry), and
  Gate 3 mandatory `2-FPS` sequential video playback review. Zero arbitrary
  color or font bans — evaluates real lived tempo, camera fluency, lighting,
  single-world cohesion, and originality.
---

# Nakkash Review — Objective 3-Gate Studio Audit

Approve only work that genuinely looks and moves like a crafted studio film —
never approve blindly from a linter pass or still contact sheet alone, and never
reject valid creative choices over arbitrary color or font dogmas.

## Strict Review Separation

When running a review pass, inspect read-only first, run all 3 gates below, and
report concrete findings (`P0` Blocker / `P1` Polish) with exact timestamps,
frame numbers, and surgical fixes.

---

## Gate 1 — Engine Layout & Technical Contract (`nakkash check`)

```bash
nakkash fonts fetch <scene.json>
nakkash check <scene.json> --json
```
- Require **`error_count == 0`** and **`warning_count == 0`** (unless a specific
  macro bleed carries an explicit `"check": {"offscreen": "intended"}`).
- Confirm all external fonts are locked in `<scene>.fonts.lock`.

---

## Gate 2 — Objective Pixel Integrity & Neutral Physics (`check_video_integrity.py`)

After rendering the master `.mp4` (`nakkash render scene.json --quality precise --dither --out film.mp4`), run:

```bash
python3 scripts/check_video_integrity.py <film.mp4> --json
```
- **Hard Pass Criteria (`P0` if breached):**
  - `dead_frame_ratio == 0.000` (zero blank/black/empty frames).
  - `frame0_alive == true` (Frame 0 carries real visual intent).
  - `wcag_flash_max_1s <= 3` (photosensitive safety; contiguous monotonic wipes count as one transition).
- **Neutral Telemetry (Interpret With Director Eyes, Never Blindly):**
  - `cuts_per_min`, `shot_dur_med_s`, `first_cut_s`, `static_05s_pct`,
    `continuous_cam_pct`, `palette_stability`, `color_entropy_med`.
  - Compare against the film's intended genre (a calm single-take optical piece
    naturally has `0–2` cuts and continuous camera glide; on minimalist bright
    cyclorama product films where >55% of pixels are clean sweep, rely on
    `static_05s_pct == 0.0%` rather than `continuous_cam_pct`; energetic SaaS
    and reels live around `1.2–2.2 s` median shots).
  - Optional quick visual grid: `nakkash render <scene.json> --frames 0,24,... --sheet sheet_12.png --columns 4 --tile-width 480`.

---

## Gate 3 — Mandatory `2-FPS` Rendered Video Playback Audit (`P0` Gate!)

Still contact sheets hide sluggish holds, frozen screens, clunky transitions,
and style clashes. **ALWAYS watch the actual rendered `.mp4` sequentially at
`2 FPS`** (`read_file` with `VideoOptions`, `ContentLayers: ["frames"]`, `FPS: 2`)
and grade honestly on five clear director questions:

1. **Mute-Test Clarity (0–2 s & Overall):** Watching on mute at half-screen, is
   it immediately obvious what the product/subject is, what action happens, and
   what transforms?
2. **Real Tempo & Zero Unintentional Dead Air:** Does the film feel alive from
   `00:00.000` onward? Are there any accidental consecutive frozen `0.5 s` frames
   inside active beats (excluding an intentional calm title/end hold)?
3. **Fluent Camera & Physical Transitions:** Do beats connect through motivated
   camera continuity, portals, object morphs, directional wipes, or `v != 0`
   velocity carries — rather than dead jarring jump cuts?
4. **Single-World Cohesion & Real Materiality:** Does the entire film live in
   ONE calibrated light/material world with genuine depth (real lighting,
   shading, grain, photography, or crisp studio 3D) — zero flat unlit wireframe
   boxes, zero clashing multi-style collages, zero fake HUD/telemetry clutter?
5. **Originality (`ORIG-01` Anti-Clone):** Is the visual concept derived
   natively from the brief's own mechanics rather than cloning a recognizable
   reference video's props, palette, or shot list?

### Verdict
- **`PASS`:** Gate 1 `0E/0W`, Gate 2 `0` dead frames & WCAG safe, AND all 5
  questions in Gate 3 answered honestly YES with zero `P0` defects.
- **`REVISE`:** Any `P0` defect — list exact timestamps (`00:03.500`), root
  cause, and the exact surgical fix before re-rendering.
