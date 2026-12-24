# Nakkash Exact Scene JSON Syntax & Pitfalls

Quick verified syntax reference so scenes parse cleanly on the first run:

1. **Root required keys:**
   ```json
   {
     "nakkash": 1,
     "fps": 24,
     "size": "1920x1080",
     "dur": "240f",
     "bg": "#F5F4F0",
     "labels": { "b1": "0f", "b2": "72f", "end": "240f" }
   }
   ```
2. **Comps require explicit `"size"` and `"dur"`:**
   ```json
   "comps": {
     "c_b1": {
       "size": "1920x1080",
       "dur": "72f",
       "shutter": "180 -90 16",
       "layers": [
         { "id": "bg", "rect": "1920x1080", "at": "center center", "fill": "#F5F4F0" }
       ]
     }
   }
   ```
3. **Layer time window (`"span"`), transforms & `"anim"` curves:**
   - Active layer time window is `"span": "0f-48f"` (NOT `"in"`/`"out"`, which are animation preset strings like `"fade-up 40px 12f out-cubic"`).
   - **Delayed video/comp sync (`"offset"`) — CRITICAL local-clock rule:** If a `video` or `comp` layer starts later than frame 0 (e.g. `"span": "72f-212f"`), set `"offset": "72f"` so media starts at its own frame 0. **Warning:** `"offset"` ALSO shifts that layer's own `"anim"` keyframes into offset-local time (`0f` = layer start, NOT comp frame `72f`!). Using comp-time keyframes (`"72f" -> "84f"`) on a layer with `"offset": "72f"` evaluates at `t - 72f` and leaves it stuck at its initial value (e.g. `opacity: 0`)! Either author its `"anim"` keys in local time (`"0f" -> "12f"`), or drive opacity/transforms on a wrapper/matte without `"offset"`.
   - Transform property names: `"position"` / `"x"` / `"y"` (note: `"x"`/`"y"` in `"anim"` are absolute canvas pixels, or pivot-local when parented), `"scale"` (float multiplier, `1.0` = 100%), `"rotate"` (degrees, NOT `"rot"`), `"opacity"` (`0..1`).
   - **Outgoing-segment ease rule:** In `"anim": { "scale": [["0f", 1.0, "cubic(0.65,0,0.22,1)"], ["46f", 2.96]] }`, the curve on keyframe `i` governs the **outgoing** segment `i -> i+1` (putting a curve only on the final arriving keyframe leaves the preceding segment linear!).
   - Prefer explicit inline curve strings (`"cubic(0.16,1,0.3,1)"`, `"speed(0,0.18,0,0.96)"`, `"spring(0.45,10f)"`) inside `anim` tuples; if using object keys `{"t":"0f","v":0,"curve":"name"}` with root `"eases"`, verify with `nakkash check`.
4. **Media layers (`"video"` & `"image"`) require explicit `"box": [w, h]`:**
   ```json
   { "id": "plate", "video": "assets/clip.mp4", "box": [1920, 1080], "at": "center center" }
   { "id": "still", "image": "assets/art.png",  "box": [1920, 1080], "at": "center center", "blend": "multiply" }
   ```
   *(Capture video plates with `+4f` extra duration beyond comp `"dur"` to avoid EOF black frames! Full-bleed `1920x1080` matte-wiped media layers touching `x=0` mid-wipe can trigger `W unsafe`; add `"check": { "unsafe": "intended" }` on full-bleed wiped media layers only — never on text.)*
5. **Typography syntax:**
   - Weight belongs inside `"font": "Family Size Weight"` (e.g. `"Instrument Sans 96 700"`). Variable fonts resolve only to their named weight instances (e.g. `JetBrains Mono` supports `400`/`500`/`700`).
   - Text color uses `"fill": "#111111"`.
   - Alignment, italic, tracking & kerning ALL belong inside `"style"` (NOT top-level layer keys!): `"style": { "align": "left", "italic": true, "tracking": -20, "kerning": "optical" }` (add `"lang": "tr"` for Turkish shaping).
   - **Center-anchoring gotcha:** even with `"style": { "align": "left" }` and `"box": [w, h]`, `"at"` centers the text box unless you set explicit `"anchor": [0, 0]` (or offset `"at"` by `+w/2`).
6. **Vector `shapes` syntax:**
   - Geometry and paint are separate items inside a `group`; ellipses take `[w, h]` arrays; shape `rect` uses `"position": [x, y]` and `"round": r` (NOT `"at"`); static `trim` takes a `0..1` float (`{"trim": 0.75}`), while **animated `trim`** animates `"end"`/`"start"`/`"offset"` (`{"trim": 1.0, "anim": {"end": [["0f", 0.0, "cubic(0.16,1,0.3,1)"], ["24f", 1.0]]}}`); `path` commands use tight tokens with no space after command letters (`"M-18,18 C-4,18 4,6 18,-14"`):
   ```json
   {
     "id": "mark",
     "at": "960 540",
     "shapes": [
       { "group": [{ "ellipse": [88, 88] }, { "stroke": "#111111", "width": 6, "cap": "round" }] }
     ]
   }
   ```
7. **Pivots & parenting:**
   - Declare a pivot with `"pivot": true, "at": "960 540"`; children reference `"parent": "<pivot_id>"` in pivot-local coordinates (`"at": "0 0"`).
   - **Important:** `parent` inherits `position`, `scale`, and `rotate`, but **NOT `opacity`** — animate `opacity` or set `"span"` directly on child layers!
8. **Track mattes (`matte`):**
   - Place a sibling `"hidden": true` `rect`/`shapes` layer and bind `"matte": "<mask_id> alpha"`.
   - For text baseline reveals, leave `>= 0.35 * font_size` below baseline for descenders (`g, j, p, q, y, ğ, ç, ş`).
9. **Common `fx` schemas & adjustment layers (`adjust: true`):**
   - Adjustment layers require an opaque Layer 0 ground `rect` (`"1920x1080"`) underneath:
   ```json
   { "id": "grain", "adjust": true, "rect": "1920x1080", "at": "center center", "fx": [{ "grain": 0.016, "size": 1.0 }] }
   ```
   - Exact effect keys & neutral defaults:
     - **Blur:** `{"gaussian-blur": 18}` (NOT `"blur"`) or `{"lens-blur": 12, "roundness": 1.0}`.
     - **Glow:** `{"glow": 24, "threshold": 0.6, "intensity": 0.5}`.
     - **Color grade (flat keys):** `{"grade": 0, "temperature": 0, "contrast": 0, "saturation": 1.0, "vibrance": 0, "highlights": 0, "shadows": 0}` — `"grade"` is the **exposure EV delta** (`0` = neutral; `1.0` = `+1 EV` overexposure!).
10. **Perspective `corner-pin` (EXACT verified syntax):**
    - Place 4 named corner pivots clockwise (`scr-tl`, `scr-tr`, `scr-br`, `scr-bl`) and bind on the screen layer using `"corner-pin": [0, 0]` (zero offset delta) alongside `"pivots": "scr"`:
    ```json
    "fx": [{ "corner-pin": [0, 0], "pivots": "scr" }]
    ```
    *(Non-zero `[dx, dy]` adds an offset on top of the pivots; standalone explicit quad corners without pivots use `"corner-pin"`, `"top-right"`, `"bottom-right"`, `"bottom-left"`.)*
11. **External OFL fonts:**
    - Always run `nakkash fonts fetch scene.json` so `.fonts.lock` pins exact SHA-256 hashes for 100% reproducible offline rendering.
    - Note: `nakkash fonts fetch` rewrites `scene.json` in place (injecting `"fonts": ["scene.fonts.lock"]` and compacting JSON) — keep `"fonts": ["scene.fonts.lock"]` intact if you regenerate `scene.json` afterward.

---

## Native Nakkash Moves & Presets Quick Reference

| Want | Write |
| --- | --- |
| Words readable at once that still arrive | `"in":"slam 10f out-expo"` (from scale 1.6) or `"in":"rise 60px 10f out-back"` (from below); both stay opaque (set `span` to start with the entrance) |
| A line or words fading into place | `"in":"fade-up 40px 12f out-cubic"` or `"in":"fade-up word 24px 10f out-cubic stagger 3f"` |
| Staggered wave of shapes / grid | `{"repeater":24,"position":[56,0],"stagger":3,"order":"center"}` |
| Matched push between beats | `"in":"push-up 12f in-out-cubic"` on incoming beat, `"out":"push-up 12f in-out-cubic"` on outgoing beat, both with `"mblur":true` |
| Deforming puppet mesh | `{"puppet":[{"pin":[20,0]},{"pin":[220,0]},{"pin":[420,0],"anim":{"move":"0,0 -> -132,188 @0-1.5s in-out-cubic"}}],"spacing":10,"expansion":6}` |
| Two-bone IK chain | Two `"bone"` layers, second parented to first's tip with `"ik":"aim cw"` (or `ccw`), animate the `aim` pivot |
| 3D card swinging in / camera-facing sprite | `"3d":true,"in":"swing-in 18f out-back"` / `"3d":true,"auto-orient":"camera"` |
| Tracked footage `corner-pin` | `nakkash ml track scene.json clip.tracks[screen] --to screen --corners` (with `--features ml`), then `"fx":[{"corner-pin":[0,0],"pivots":"screen"}]` |
| Multi-stop shape gradient | `{"ellipse":[600,600]},{"gradient-fill":[{"stop":"#05071A"},{"stop":"#33298A","offset":0.6},{"stop":"#0E5260","offset":1}],"type":"radial","start":[0,0],"end":[300,0]}` |
| Native 3D lit solids / spheres / slabs | `light` layers (`directional`/`ambient`/`point`/`spot`) alongside `"sphere":120` or `"3d":true,"extrude":60,"bevel":8,"side":"#2B2F7A"` |
| Motion along a path | `"along":"orbit/ring"` with `"anim":{"along-progress":{"keys":[[0,0],["12s",1]],"repeat":"cycle"}}` and `"auto-orient":"path"` |
| Shared styles / scene compaction | Declare reusable presets under root `"styles"` and reference `"inherits":"<name>"`; run `nakkash compact` on finished scenes |
