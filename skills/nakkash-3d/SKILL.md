---
name: nakkash-3d
description: >-
  Single-engine 3D look-development, studio lighting, and animation pipeline
  using headless Blender 5.2 (EEVEE Next for fast drafts/stylized 3D and Cycles
  GPU + Denoise + AgX for photorealistic finals). Covers procedural PBR
  micro-materials, 3-point softbox and negative-fill lighting, grounded
  cyclorama contact shadows, optical camera DOF, and clean transparent or
  full-bleed video handoff into Nakkash. Use for any real 3D hardware, objects,
  sculptural forms, cloth, clay, or optical studio scenes.
---

# Nakkash 3D — Headless Blender 5.2 Studio Pipeline

Use **Blender 5.2** as the single 3D modeling, physics, lighting, and rendering
engine. Never use plastic-looking bare raster shaders for real 3D hardware or
sculptural product shots.

## 1. Two-Gear Render Workflow (Fast Draft -> Photorealistic Final)

Keep iteration fast without sacrificing final cinema realism by switching ONE
parameter in the same headless `bpy` script:

1. **Gear 1 — EEVEE Next Draft (`~5–15 s` / 100 frames @ 1080p Metal GPU):**
   - Use `BLENDER_EEVEE_NEXT` (or `BLENDER_EEVEE` in 5.2) with soft shadows +
     AgX color management to verify silhouette, camera arc, framing, and tempo
     in seconds!
   - Also ideal as the **final engine** for stylized clay, matte graphic 3D, or
     bold sculptural animation where multi-bounce glass caustics aren't needed.
2. **Gear 2 — Cycles GPU Final (`~30–90 s` / 100 frames @ 1080p Metal/CUDA):**
   - Switch to `CYCLES` (`METAL` on macOS ARM64, `CUDA`/`OPTIX` on NVIDIA)
     with `samples = 48–64`, `use_denoising = True` (`OPENIMAGEDENOISE`),
     `max_bounces = 8`, and `AgX` (`Medium High Contrast` or `Punchy`).
   - Mandatory for brushed metal, real glass refraction, subsurface scattering
     (ceramic/silicone), recessed glowing LEDs, and physical softbox speculars.

---

## 2. Five Non-Negotiable 3D Realism Laws

1. **Zero Flat Plastic — Multi-Scale PBR Micro-Textures:**
   - Never assign a single flat `Principled BSDF` roughness value!
   - Drive `Roughness` and subtle `Bump` (`Strength 0.015–0.05`) with layered
     procedural `ShaderNodeTexNoise` (anisotropic stretched UV noise for brushed
     metal, high-frequency micro-grain for anodized aluminum/ceramic, subtle
     clearcoat `0.15–0.35` on glass/enamel).
   - Add real chamfered bevels (`BEVEL` modifier, `segments = 3–5`, `width = 0.002–0.008 m`)
     on every machined edge so studio softboxes produce crisp specular catchlights.
2. **Zero Floating Void — Grounded Physical Studio Environment:**
   - Never float 3D hardware in empty `#000000` or `#FFFFFF` void unless
     deliberately shooting an isolated dark-rim macro silhouette!
   - Seat hero objects on a smooth curved studio **cyclorama sweep** or matte
     architectural tabletop receiving real raytraced **contact shadows** and
     subtle bounce light.
3. **3-Point Softbox + Black Negative-Fill Studio Lighting:**
   - **Key Softbox (`AREA`, `RECTANGLE`):** large soft emitter (`size 2.5–4.0 m`)
     positioned off-axis (`35°–55°`) to carve form and smooth specular roll-off.
   - **Grazing Rim Light (`AREA`):** narrow vertical strip light behind/beside
     the object separating chamfered edges cleanly from the ground.
   - **Black Negative-Fill Flags:** place matte dark absorber planes (`Roughness 0.95`,
     `Base Color 0.01`) flanking metallic/glass edges so reflections show deep,
     sculpted dark contrast bands instead of washed-out gray! On bright daylight
     cycloramas, set `flag.visible_camera = False` and `flag.visible_shadow = False`
     (keeping `flag.visible_glossy = True`) so flags sculpt metal reflections
     without casting dark rectangles onto the floor. On dark tabletops, keep floor
     `Metallic` low (`0.20–0.32`, anodized `Roughness 0.48–0.64`) or elevate flags
     out of floor grazing angles so flag edges never mirror as harsh rectangles in
     the tabletop.
   - **Scale Wattage to Real Object Size & Blender 5.2 Nodes:** centimeter-scale
     tabletop hardware (`~0.08–0.12 m`) needs `4–15 W` area lights (not `200 W`,
     which clips highlights). In Blender 5.2, shader nodes on materials and worlds
     are enabled by default — omit deprecated `use_nodes = True`.
   - Set World background very low (`0.02–0.08`) or use a clean studio HDRI —
     let physical area lights shape the image.
4. **Telephoto Cinema Lens & Optical Depth of Field:**
   - Use **`65–105 mm`** focal length (flattering product proportions without
     cheap wide-angle distortion) and subtle real DOF (`use_dof = True`,
     `focus_object = hero_target`, `aperture_fstop = 2.8–4.5`).
   - Animate camera on smooth Bezier rigs (empty target + smooth orbit, macro
     pullback, or gentle push-in — `2–4 s` continuous sweeps, zero jerky cuts).
5. **Clean Handoff Into Nakkash:**
   - **Full-bleed 3D shots (preferred when grounded on cyclorama):** render PNG
     sequence (`1920x1080`, `24 fps`) -> pack crisp H.264 `crf 13` `.mp4` with
     `+4f` duration cushion beyond the Nakkash comp span.
   - **Transparent 3D hero overlays:** set `scene.render.film_transparent = True`,
     render `RGBA` PNGs -> pack lossless cross-platform **`qtrle` ARGB `.mov`**:
     ```bash
     ffmpeg -y -framerate 24 -i /tmp/b3d/%05d.png -c:v qtrle -pix_fmt argb assets/hero3d_alpha.mov
     ```

---

## 3. Headless Blender 5.2 Execution Pattern

Always preview 3 keyframes first (`0`, mid, end) via `read_file` before
rendering the full frame sequence:

```bash
# 1) Fast 3-keyframe visual lookdev check (~3s)
blender --background --python build_3d.py -- --mode preview --out /tmp/b3d_prev

# 2) Full 24fps sequence render (EEVEE Next draft OR Cycles GPU final)
blender --background --python build_3d.py -- --mode final --engine cycles --samples 48 --out /tmp/b3d_seq
ffmpeg -y -framerate 24 -i /tmp/b3d_seq/%05d.png -c:v libx264 -crf 13 -pix_fmt yuv420p assets/shot3d.mp4
rm -rf /tmp/b3d_seq
```

### Minimal GPU + AgX Boilerplate Inside `build_3d.py`

```python
import bpy

def configure_render(scene, engine="CYCLES", samples=48, transparent=False):
    scene.render.resolution_x = 1920
    scene.render.resolution_y = 1080
    scene.render.resolution_percentage = 100
    scene.render.fps = 24
    scene.render.film_transparent = transparent
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGBA" if transparent else "RGB"
    scene.view_settings.view_transform = "AgX"
    scene.view_settings.look = "AgX - Medium High Contrast"

    if engine == "CYCLES":
        scene.render.engine = "CYCLES"
        scene.cycles.samples = samples
        scene.cycles.use_denoising = True
        scene.cycles.denoiser = "OPENIMAGEDENOISE"
        scene.cycles.max_bounces = 8
        prefs = bpy.context.preferences.addons["cycles"].preferences
        for dev_type in ("METAL", "OPTIX", "CUDA"):
            try:
                prefs.compute_device_type = dev_type
                prefs.get_devices()
                if any(d.type == dev_type for d in prefs.devices):
                    for d in prefs.devices:
                        d.use = (d.type == dev_type)
                    scene.cycles.device = "GPU"
                    break
            except Exception:
                pass
    else:
        scene.render.engine = "BLENDER_EEVEE"
        scene.eevee.taa_render_samples = 32
```
