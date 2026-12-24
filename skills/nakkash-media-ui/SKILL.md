---
name: nakkash-media-ui
description: >-
  Studio production craft for 2D visual assets in Nakkash: live interactive
  product UI via Retina 2x capture (`capture_ui.mjs`), real cinema footage and
  perspective `corner-pin` integration, editorial photography and hand-crafted
  2D textures (`image-generator`), and calibrated typography (from monumental
  editorial headlines to whisper-quiet minimal captions). Use whenever building
  product interfaces, software demos, live-action hybrids, illustrated worlds,
  or kinetic typography in Nakkash.
---

# Nakkash Media, Live UI & Typography Craft

Real flagship launch films never settle for generic flat HTML mockups or blurry
stock wallpaper. Match each 2D visual layer to genuine studio craft:

---

## 1. Live Interactive Product UI (`capture_ui.mjs` — `2×` Retina)

Use headless Chrome Retina capture (`scripts/capture_ui.mjs`) strictly
for **living, interactive software** — never static flat slides or card-in-card
dashboard soup.

### Four Rules of Non-Slop Live UI
1. **Stage Like a Camera, Not a Help-Center Recording:**
   - **Screen-Dive Integration:** start inside real footage or a clean physical
     frame, glide smoothly into full-bleed (`100%`) living UI, or pull back out
     onto a filmed device (`corner-pin`).
   - **Edge-Bleeding Scale & Optical Focus:** bleed dense real interfaces off
     all four edges with shallow optical tilt-shift depth-of-field and Z-elevated
     popovers, OR execute committed **`2.0×–2.6×` smooth zooms** straight into
     the active control where the change happens.
   - **Hero-Scale Readability:** story-carrying text, prompts, buttons, and
     transformed outputs must read effortlessly at **`24–56 px` effective 1080p
     height** (zero ant-sized `10 px` sidebar clutter).
2. **Living Physics Every Frame (`window.setTime(t)`):**
   - Drive every reveal, tab slider, hover highlight, and press recoil with
     **analytical damped springs** (`stiffness 300–480, damping 24–28`) — never
     CSS `transition:` or 1-frame binary state jumps.
   - Move pointers along **curved quadratic Bezier arcs** with hover
     anticipation (`3–4f`) and tactile click compression (`scale 0.96 -> 1.00`).
   - Use **live morphs**: tables transforming into charts, live word typing,
     sliding shared active pills, physical `LTR <-> RTL` layout mirroring, and
     live `<canvas>` motion (or `background: transparent` `qtrle ARGB` chrome
     playing over live 4K video/3D!).
3. **Real Surface Hierarchy (No Boilerplate Card Soup):**
   - Structure interfaces with `1 px` architectural hairlines, crisp alignment,
     top specular bevels (`inset 0 1px 0 rgba(255,255,255,0.08)`), real
     photographic portrait avatars (`object-fit: cover`), and bespoke local
     `@font-face` files — zero stacked `.kpi-card` boxes or fake glowing status
     dots.
4. **Capture Command (+4f EOF Cushion):**
   ```bash
   # Opaque full-bleed 2x Retina 1080p plate:
   bun scripts/capture_ui.mjs plate.html /tmp/ui_seq/ --width 960 --height 540 --dpr 2 --fps 24 --dur 4.2 --opaque
   ffmpeg -y -framerate 24 -i /tmp/ui_seq/%05d.png -c:v libx264 -crf 12 -pix_fmt yuv420p assets/ui_plate.mp4
   rm -rf /tmp/ui_seq

   # Transparent RGBA chrome over live footage / 3D:
   bun scripts/capture_ui.mjs chrome.html /tmp/ui_alpha/ --width 960 --height 540 --dpr 2 --fps 24 --dur 4.2
   ffmpeg -y -framerate 24 -i /tmp/ui_alpha/%05d.png -c:v qtrle -pix_fmt argb assets/ui_alpha.mov
   rm -rf /tmp/ui_alpha
   ```

---

## 2. Active Cinema Footage & Editorial Photography

Top-performing launch films frequently anchor digital software inside **real
human cinema, physical devices, or tactile editorial imagery**:

1. **Active Roles (Never Passive Blurred Wallpaper Only):**
   - **Screen-Dive `corner-pin`:** pin live Retina UI pixel-tight into a filmed
     laptop or phone screen (`--lock-camera` when synthesizing light plates so
     quad corners hold `0 px` slip; bind clockwise `scr-tl/-tr/-br/-bl`), then
     zoom seamlessly into `100%` full-bleed UI.
   - **Live-Action Storytelling + Quiet Type:** hold an unbroken, well-lit real
     footage shot carrying real human tension or humor, overlaid with ONE calm,
     high-contrast typographic line in genuine negative space.
   - **Optical Before -> After Razor Wipe:** sweep a crisp hairline sibling
     `matte` across identical moving footage to prove a real transformation.
   - **Hand-Crafted Editorial Photography & Painterly 2D (`image-generator`):**
     generate cohesive 35mm film photography (consistent lighting & color
     science across all stills!) or rich hand-painted/textured 2D illustration
     plates — never sterile empty placeholders. *(Note: `image-generator` writes
     `.jpg` files into the artifact directory — copy/resize/cut out alpha into
     your project's `assets/*.png` before binding in `scene.json`.)*
2. **Unify Under One Film Grade:**
   - Match white balance, black point, and subtle cinema grain across multi-clip
     edits with Nakkash `grade` + adjustment `grain` (`0.014–0.020`, `size: 1.0`).
   - Ban cheap gimmick transition effects (`radial-fast-blur` zoom bursts,
     fake `fractal-noise` light-leak smears, giant text zoom-throughs).

---

## 3. Typography Craft (Expressive OR Whisper-Quiet — Zero Cliché Chrome)

Match typography strictly to the film's personality — **both** monumental
expressive display faces (`Bricolage Grotesque`, `Instrument Serif`, `Syne`,
`Archivo`) AND ultra-quiet, restrained neutral grotesk (`Instrument Sans`,
`Schibsted Grotesk`, `Inter Variable`, `Hanken Grotesk`) produce studio-grade
work when hierarchy and spacing are disciplined:

- **Clear Hierarchy & Optical Kerning:** separate adjacent tiers decisively
  (`>= 1.6×`), tighten display tracking (`-15` to `-30`), set
  `"kerning": "optical"` on proportional voices, and keep monospace strictly
  for real code, keys, or genuine numerical readouts.
- **Exact Nakkash Syntax & Pinning:** write `"font": "Family Size Weight"`,
  `"fill": "#..."`, `"style": { "tracking": -20, "kerning": "optical" }` (add
  `"lang": "tr"` for Turkish shaping), and pin external faces with
  `nakkash fonts fetch scene.json`. Tip: the locked OFL `.ttf` files cached by
  `nakkash fonts fetch` (indexed by the `sha256` in `<scene>.fonts.lock` inside
  the OS user cache directory, e.g. `Library/Caches/nakkash/fonts/<sha256>` on
  macOS or `$XDG_CACHE_HOME/nakkash/fonts/<sha256>` on Linux) can be copied into
  your project's `assets/fonts/` folder so HTML `capture_ui.mjs` plates share
  pixel-identical `@font-face` typography with Nakkash text layers.
- **Varied Reveal Mechanics:** choose the mechanic native to the film's world —
  live streaming word typing, directional rule wipes, subtle optical opacity/scale
  whisper on pure black/white, horizontal mark lockups, or baseline `matte`
  lifts (`>= 0.35 * font_size` descender clearance) — never repeating one
  identical trick on every shot.
- **Legibility & Hold Discipline:** satisfy `nakkash check` WCAG contrast
  (`>= 4.5:1` / `>= 3.0:1` large) and readable hold time
  (`>= max(0.5 s, chars / 20 s)`).
