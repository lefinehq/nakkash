---
name: nakkash-motion
description: >-
  Studio animation architecture, empirically calibrated tempo, fluent camera
  continuity, and pure domain-agnostic spatial transition mechanics for Nakkash
  films. Grounded in 231 curated reference videos (liked vs rejected contrast)
  and frame-by-frame motion choreography. Use for pacing, shot structure,
  3-layer motion depth, secondary action, easing curves, velocity chaining, and
  seamless camera-driven transitions.
---

# Nakkash Motion — Fluent Camera, Tempo & Animation Architecture

Professional motion design does not feel like slides popping on and off screen.
It feels like **one continuous, physically weighted world** where the camera,
light, and objects carry unbroken momentum from Frame 0 to the final resolve.

---

## 1. Empirically Calibrated Tempo & Pacing (231-Video Benchmark)

Measured contrast between top-ranked studio films and rejected sluggish attempts:

| Metric | Studio Target | What To Avoid |
| --- | --- | --- |
| **Frame 0 readiness** | **Alive at `0.00 s`** (visual intent, light, or motion already in progress via negative `"offset"` or Frame 0 state) | Black/empty fade-ins or delayed first motion |
| **First major visual turn** | **`2.0–3.2 s`** (commit early to the product, world entry, or core transformation) | `5+ s` static intro holds |
| **Genre shot cadence (median)** | **High-energy reels / kinetic:** `1.1–1.5 s` (`28–38 cuts/min`) · **SaaS / Brand / 3D:** `1.8–2.4 s` (`16–24 cuts/min`) · **Single-take optical / cinema:** unbroken `4–12 s` continuous camera sweep | Sluggish `4–6 s` motionless slides (`< 11 cuts/min`) OR senseless `0.3 s` jump-cut strobing |
| **Cadence contrast (`p75 / p25`)** | **`2.0×–2.6×`** — alternate brisk action beats with brief readable holds (`fast-fast-slow`) | Robotic metronome where every beat lasts exactly `2.0 s` |
| **Living camera presence** | Continuous purposeful drift, push-in, pullback, parallax, or focus pull inside longer shots | Locked static screen recordings where nothing moves across consecutive `0.5 s` windows |

---

## 2. Three-Layer Animation Structure & Secondary Motion

Never animate a lone flat box in empty space. Build every hero beat with three
coordinated layers:

1. **Spatial Stage / Ground (Depth Layer):** subtle camera drift (`1.00 -> 1.05×`),
   parallax planes, shifting directional light, or shallow depth-of-field bokeh
   keeping the space alive.
2. **Hero Lead (1 Focal Action):** owns the viewer's eye, primary sculpted ease,
   and causal event (e.g., cursor dragging a table into a chart, hardware angle
   catching key light, page hinging `LTR -> RTL`).
3. **Secondary Motion & Follow-Through (The Fluency Secret):**
   - **Anticipation (`2–4f`):** hover highlight or subtle micro-coil right
     before a click, launch, or flip.
   - **Follow-Through (`2–5f` lag):** shadows shifting cleanly with tilt,
     secondary labels settling slightly after the hero element, subtle spring
     recoil on clicks (`scale 0.96 -> 1.00`).
   - **Role Restraint:** Keep `<= 3` independent movers on any frame (`crowd`
     limit `4`); parent coupled elements under one `pivot: true`. Never animate
     a container and stagger its children simultaneously — settle the container
     first or carry one continuous move.

---

## 3. Six Fluent Camera & Physical Transition Operators

Avoid dead, unmotivated jump cuts between unrelated layouts. Link beats using
pure domain-agnostic spatial operators driven by elements already on screen:

| Operator | Physical Mechanism | Fluency Rule |
| --- | --- | --- |
| **1. Screen / Aperture Portal** | Camera glides smoothly INTO an existing screen, frame, or opening (`1.0× -> 4.5×`), seamlessly becoming Shot B's full-bleed canvas (or pulls back out of UI onto a physical laptop/phone!) | Match incoming scale velocity (`v != 0`) so there is zero pause at the seam |
| **2. Object-to-Object Morph** | A hero element at the end of Beat A physically transforms its geometry/role into Beat B's hero (e.g., brand mark morphing into live UI header, data table morphing into radial chart, exiting ribbon becoming progress bar) | Anchor outgoing and incoming centroids within `<= 12%` of canvas diagonal |
| **3. Continuous Single-Take Dolly / Optical Pull** | Keep ONE unbroken shot while the camera smoothly pulls back (`300% -> 100%`), tracks diagonally across edge-bleeding software, or pulls shallow DOF focus from Plane A to Plane B | Prefer one choreographed camera move over chopping `Wide -> Macro -> Wide` jump cuts |
| **4. Velocity Match-Cut (`v != 0`)** | Beat A exits on peak directional velocity (`x`, `y`, `scale`, or `rotate`); Beat B enters on the exact same vector and peak speed (`0` dead stop at the cut) | Enable `"shutter": "180 -90 16"` and `"mblur": true` when speed exceeds `11 px/f` |
| **5. Directional Wiper (Sweeper)** | An active moving edge, rule, cursor, or mass sweeps across `100%` of the frame axis, revealing Beat B directly behind its trailing edge | Drive the wipe from a motivated element already present in Beat A |
| **6. 3D Surface / Axis Flip** | A plane or object rotates `90°–180°` in 3D perspective (`rotateY` / `rotateX`), revealing the next face, mirrored state, or brand lockup smoothly | Use a matching tonal ground behind the rotating surface to avoid jarring black/white flashes |

---

## 4. Sculpted Easing, Velocity Chaining & Motion Blur

- **Never use flat `linear` on hero moves** (fails `nakkash check` `easing` rule
  `peak/mean >= 1.4×`). Use sculpted inline curve strings inside `anim` tuples
  (remember: the curve on keyframe `i` applies to the **outgoing** segment
  `i -> i+1`!), or declare named `"eases"` at root when using object keyframes
  `{"t":"0f","v":0,"curve":"enter"}`:
  ```json
  "eases": {
    "enter": "cubic(0.16, 1, 0.3, 1)",
    "glide": "cubic(0.65, 0, 0.22, 1)",
    "exit":  "cubic(0.70, 0, 0.84, 0)",
    "settle": "spring(0.45, 10f)"
  }
  ```
- **Chain `v != 0` velocity** across pass-through keyframes (anticipation ->
  action -> settle) instead of stopping dead (`v = 0`) at mid-points.
- **Deterministic JS Physics (for `capture_ui.mjs`):** Use analytical damped
  harmonic springs (`stiffness 300–480, damping 24–28`) and quadratic Bezier
  cursor arcs — never CSS `transition:` or straight-line pointer slides.
- **Motion Blur:** Always enable `"shutter": "180 -90 16"` on comps and
  `"mblur": true` on fast-moving layers/pivots (`> 11 px/f` @1080p) so fast
  camera moves and whips feel silky and pass `nakkash check` with zero `judder`.
- **Zero Dead Frames:** Never insert fade-to-black pauses or empty transition
  frames between beats (`dead_frame_ratio == 0.000`).
