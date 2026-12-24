---
name: nakkash
description: >-
  Core authoring contract, 5-tool studio production stack, 10-rule `nakkash check`
  engine spec, and 6-skill router for creating motion graphics and product launch
  videos with the nakkash CLI. Use as the entry point for any Nakkash video task:
  choosing the right production medium, writing scene JSON, locking fonts,
  running `nakkash check`, rendering previews or final video, and routing to
  direction, motion, Blender 5.2 3D, media/live-UI, and review skills.
---

# Nakkash — Core Video Authoring Contract & 6-Skill Router

Build studio-grade, completely original motion films with **Nakkash** as the
master compositor, timeline, typography, vector, camera, and verification
engine. Every principle in this suite is distilled directly from empirical
frame-by-frame analysis of high-craft launch films, showreels, hardware spots,
and live-UI commercials — with zero rigid house templates and zero arbitrary
color or font bans.

## 1. The Clean 5-Tool Studio Stack

Choose the leanest tool that achieves real light, material, and motion quality
for each shot — never force every subject into flat HTML boxes:

| Tool | Exact Role | When To Use |
| --- | --- | --- |
| **`nakkash` CLI** | Master compositor, timeline (`labels`/comps), vector shapes, kinetic typography, 2.5D/3D `camera` + DOF, `corner-pin`, 35mm `grade`/`grain`/`glow`/`lens-blur`, `nakkash check`, and `--quality precise --dither` master encode | Always — owns the master timeline, font lock, layout verification, and final composite |
| **`Blender 5.2` (headless GPU)** | Single 3D engine: **EEVEE Next** for fast `5–15 s` timing/framing drafts & stylized 3D; **Cycles Metal/CUDA GPU + Denoise + AgX** for photorealistic hardware, glass, metal, clay, cloth, softbox light, and contact shadows | Any true 3D object, physical product, sculptural form, or optical studio lighting |
| **`capture_ui.mjs` (Retina `2×` HTML/Canvas)** | Deterministic `window.setTime(t)` live software capture (`qtrle ARGB` transparent `.mov` or crisp `.mp4`; bundled in `nakkash-media-ui/scripts/`) | Genuine interactive product UI: live typing, multiplayer cursors, chart/layout morphs, screen-zoom UI flows (NEVER static flat wireframe slides) |
| **Real Footage & Editorial Media** | User clips, stock footage (`nakkash-media-ui/scripts/fetch_footage.py`), or curated editorial photography / hand-painted 2D textures | Live-action + UI hybrids (`corner-pin` screen dives), editorial photography, painterly 2D worlds |
| **Objective QA Gate** | `nakkash check --json` + neutral pixel integrity check + mandatory **`2 FPS` video playback inspection** | Before every delivery — catches technical defects and real lived tempo |

---

## 2. Progressive-Disclosure 6-Skill Router

Load only the specialist skill(s) required for the current brief:

| Skill | Load When You Need |
| --- | --- |
| **`nakkash-direction`** | **FIRST step on every new film** — pick the right production medium, invent an original native visual concept (`ORIG-01` Anti-Clone), lock ONE cohesive visual world & calibrated light/material finish, and verify 1-second mute clarity |
| **`nakkash-motion`** | Tempo, shot cadence, fluent camera continuity, 3-layer animation structure, secondary motion, `v != 0` velocity chaining, sculpted easing, and 6 domain-agnostic physical transition operators |
| **`nakkash-3d`** | Photorealistic or stylized 3D in **Blender 5.2** (headless `bpy` scripts, EEVEE Next draft -> Cycles GPU final, PBR micro-textures, 3-point softbox + negative-fill, grounded cyclorama shadows, transparent plate export) |
| **`nakkash-media-ui`** | Live interactive product UI (`capture_ui.mjs`, analytical springs, curved cursors, live data/chart morphs), active cinema footage (`corner-pin`, 35mm `grade`/`grain`), editorial photography/textures, and expressive or whisper-quiet typography |
| **`nakkash-review`** | Objective 3-Gate verification (`nakkash check` `0E/0W` -> zero dead frames & WCAG flash -> mandatory `2 FPS` rendered `.mp4` playback critique) |

---

## 3. Fast Production Loop

1. **Direct first (`nakkash-direction`):** Lock a short `SPEC.md` declaring:
   - `NATIVE_CONCEPT` (original visual metaphor derived from the subject, zero reference cloning),
   - `MEDIUM_PLAN` (which shots use live footage/photo, Blender 5.2 3D, live Retina UI, or native Nakkash vector/type),
   - `VISUAL_WORLD` (one cohesive palette, light polarity, and material finish),
   - `CAMERA_AND_TRANSITIONS` (exact fluent camera arcs and physical transitions linking beats).
2. **Produce & verify hero plates first:**
   - 3D plates: preview 2–4 keyframes in Blender EEVEE Next (`~2 s`) before committing Cycles GPU final sequence.
   - Live UI plates: capture deterministic `2×` Retina sequences with `+4f` duration cushion beyond the Nakkash comp span so video layers never hit EOF.
   - Editorial/footage plates: inspect visually before compositing.
3. **Assemble clean Nakkash scene JSON (`labels` + per-beat `comps`):**
   - Pin external OFL fonts via `nakkash fonts fetch scene.json`.
   - Always place an opaque Layer 0 ground `rect` (`"1920x1080"`, `"at": "center center"`) on any comp using filters or adjustment layers.
   - Apply suggested check fixes with `nakkash edit scene.json '<fix line>'`, compare template edits with `--baseline template.json`, and factor shared styles with `nakkash compact`.
   - See `references/scene-syntax.md` for exact JSON syntax, native moves (`puppet`, `bone`/`ik`, `sphere`, `extrude`, `along`, `ml track`), and pitfalls.
4. **Pass Objective 3-Gate QA (`nakkash-review`):**
   ```bash
   nakkash fonts fetch scene.json
   nakkash check scene.json --json             # error_count == 0, warning_count == 0
   nakkash render scene.json --quality precise --dither --out film.mp4
   python3 ../nakkash-review/scripts/check_video_integrity.py film.mp4 --json
   ```
   Then **watch `film.mp4` sequentially at `2 FPS`** before delivering — never approve from still thumbnails alone!

---

## 4. Exact `nakkash check` Engine Contract (10 Rules)

| Rule | Sev | Measured Limit | Exact Fix |
| --- | --- | --- | --- |
| `offscreen` | `E` | Drawn layer stays inside canvas (may cross edge `<= 0.5 s` in motion; never rest clipped) | Keep read copy inside bounds, clip with `matte`/`comp`, or mark intentional edge bleed `"check":{"offscreen":"intended"}` |
| `unsafe` | `W` | Inside 5% title-safe margin (`1080p`: `x 96..1824`, `y 54..1026`) | Keep readable text/marks inside safe bounds |
| `judder` | `W` | Layer moving `> 11 px/f` (@1080p) for `>= 1/8 s` without motion blur | Set comp `"shutter":"180 -90 16"` and layer/pivot `"mblur":true` |
| `easing` | `W` | Move `>= 6f` (`> 2 px/f`) needs peak speed `>= 1.4×` mean speed | Use sculpted `cubic(...)`, `speed(...)`, `spring(...)`, or `out-*`; never `linear` |
| `text_hold` | `W` | Text readable (`>= 90%` opaque, speed `<= judder`) for `>= max(0.5s, chars/20 s)` | Extend beat hold after arrival |
| `crowd` | `W` | Scene-wide cap: `<= 4` independent movers (`> 2 px/f`) on any frame | Stagger entrances `2–6f` or parent coupled layers under one `pivot` |
| `overlap` | `W` | Two readable texts' glyphs collide `> 1 px` on both axes | Separate baselines + descender room |
| `contrast` | `E` | WCAG 2 ratio `>= 4.5:1` (`>= 3.0:1` at `>= 24 px` @1080p) | Adjust ground/ink polarity or add a subtle contrast scrim |
| `flash` | `E` | `>= 25%` frame flashing (`>= 0.1` luma delta) at most `3/s` | Space full-frame polarity flips cleanly |
| `pin` | `E` | `corner-pin` quad corners valid (clockwise, convex, non-crossed) | Bind clockwise `tl, tr, br, bl` via `"pivots":"screen"` (`screen-tl/-tr/-br/-bl`) |

Intentional overrides (`"check":{"<rule>":"intended"}`) are valid for deliberate macro bleeds (`offscreen`, `unsafe`, `judder`, `text_hold`, `easing`, `contrast`, `overlap`). Never suppress `crowd`, `flash`, or broken `pin`.
