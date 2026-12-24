---
name: nakkash-direction
description: >-
  Pre-production creative direction for Nakkash motion films grounded in
  empirical analysis of 231 real curated reference videos. Selects the right
  production medium (live footage, Blender 5.2 3D, live interactive UI, textured
  2D, or editorial graphics), enforces single-world visual cohesion, calibrated
  lighting and material richness, 1-second mute clarity, and strict Anti-Clone
  originality without arbitrary color or font bans. Load FIRST before SPEC.md.
---

# Nakkash Direction — Concept, Medium & Single-World Cohesion

Before writing a single keyframe or HTML tag, direct the film like a real studio
creative director. Do **not** impose arbitrary color or font bans — great motion
design works across dark cinema, bright daylight, bold chromatic gradients,
neutral grotesk, expressive display serifs, or whisper-quiet 16 px captions.

What separates genuine flagship films from generic AI slop is **medium honesty,
real light and materiality, single-world cohesion, unmistakable story clarity,
and original conceptual invention**.

---

## Step 1 — Pick the Right Production Medium (Never Force Flat CSS Boxes!)

Empirical audit of top-ranked launch films shows **no single medium fits every
brief** — forcing a hardware launch into HTML boxes or a human story into dark
wireframe cards immediately feels cheap. Choose the primary medium(s) that
genuinely serve the subject:

| Subject / Story Need | Primary Medium | Supporting Layer |
| --- | --- | --- |
| **Physical product / hardware / sculptural objects / tactile icons** | **Blender 5.2** (EEVEE Next draft -> Cycles GPU final with PBR textures, softbox lighting, real shadows) | Clean whisper-quiet or bold Nakkash typography |
| **Interactive software / collaborative canvas / workflow tool** | **Live Retina `2×` UI (`capture_ui.mjs`)** integrated with camera zooms, multiplayer cursors, live morphs, or optical tilt-shift DOF — OR **live footage + `corner-pin` screen dive** | Nakkash camera rig, matte reveals, subtle grain |
| **Human story / lifestyle / creative / brand manifesto** | **Real cinema footage (`fetch_footage.py` / user clips)** OR **hand-crafted editorial photography / painterly 2D textures (`image-generator`)** | Minimal high-contrast typography, clean UI overlay where motivated |
| **Brand identity / type system / developer concept** | **Editorial graphic & typographic choreography** in Nakkash / Retina canvas using physical layout mechanics (rules, folds, mirrors, real code/output) | Real archival paper/ink materiality or subtle optical light |

---

## Step 2 — Derive ONE Original Native Concept (`ORIG-01` — Anti-Clone Law)

Study reference films strictly for **timing physics, camera fluency, lighting
quality, and restraint** — **NEVER** clone a recognizable brand launch's color
palette, props, gags, or shot sequence!

Ask before designing Shot 1:
1. **What is THIS product's own physical or functional truth?**
   - Derive the visual metaphor directly from the product's mechanism (e.g., an
     audio engine -> acoustic waveforms & machined rotary hardware; a database ->
     query paths & live row sync; localization -> script geometry & physical
     `LTR <-> RTL` page mirroring; a collaborative editor -> live cursors
     turning raw tables directly into living charts).
2. **Anti-Clone Check:** *"Does any shot, palette combination, prop, or closing
   card replicate an existing famous launch film?"* If yes, **delete it** and
   build a fresh visual device native to this brief.

---

## Step 3 — Lock ONE Cohesive Visual World & Real Materiality

Measured empirical signals separating top-ranked studio films from rejected
attempts across 231 analyzed videos:

1. **Single-World Cohesion:** Maintain **ONE** unified color palette, light
   model, and surface language from Frame 0 to the end frame (high cross-cut
   palette stability). **Never** glue 2–3 unrelated visual styles together
   (e.g., black+blue technical wireframe -> dark tilted green table -> flat
   solid end card).
2. **Escape Default Dark-Void Habit:** Do not default to pitch black on every
   brief! Top-ranked films show rich polarity diversity — crisp daylight studio
   grounds, warm photographic mid-tones, rich graded surfaces, AND intentional
   atmospheric dark worlds when the subject calls for drama.
3. **Real Light, Shading & Texture Over Flat Solid Shapes:** Give surfaces real
   depth (`color_entropy` richness): directional softbox gradients, subtle paper
   or 35mm film grain (`grain: 0.014–0.020`), real cast/contact shadows, glass
   edge catchlights, or authentic photography — never sterile unshaded flat
   wireframe rectangles.
4. **Calibrated Color Restraint:** Even in chromatic worlds, keep color palettes
   intentional and restrained (`2–4` harmonious tones, calibrated saturation
   rather than harsh unmotivated neon soup). Any hue family — including deep
   violet, vibrant brand gradients, stark monochrome, or warm daylight — is
   welcome when backed by real lighting and cohesion.
5. **Typography Freedom With Hierarchy Discipline:** Both expressive display
   voices AND clean neutral grotesk faces (including ultra-quiet, small-scale
   centered titles alongside monumental macro visuals) are studio-proven. Ban
   only **meaningless template chrome**: fake monospace corner HUDs (`01/`,
   `24FPS`, `120 BPM`), tracked ALL-CAPS eyebrow clutter above every headline,
   and decorative thin accent bars next to text.

---

## Step 4 — Pass the 1-Second Mute Test & Bespoke Closer Check

- **Mute Clarity:** Watching on mute at half-screen size, a first-time viewer
  must immediately grasp **what the subject is**, **what concrete action or
  transformation happens**, and **why it matters**. Zero vague cryptic slogans
  (`"Redefining tomorrow"`, `"Intelligence unleashed"`).
- **Bespoke Closer:** Derive the final brand resolution natively from the film's
  world (a calm product settle, a living screen pullback, a clean mark morph, or
  an editorial typographic lockup) — **never** stamp the exact same recycled
  3-line `Title / 4-word subtitle / domain.com` card or a generic 2-circle
  placeholder icon onto every film.

Write a concise `SPEC.md` locking `NATIVE_CONCEPT`, `MEDIUM_PLAN`,
`VISUAL_WORLD`, `BEAT_ARC`, and `CLOSER_PLAN` before producing any assets.
