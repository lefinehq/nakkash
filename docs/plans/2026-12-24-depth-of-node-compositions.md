Status: Planned · 2026-12-24

# The 3D tools of a composition of nodes

**Goal:** a `.comp` whose picture is made by `Renderer3D` draws. Today such a tool is named in the report and its picture is left out. A title whose text runs through one is therefore empty.

**What it is not:** a renderer of models. Planes seen through a camera are what the engine has ([D58](../design/decisions/D058-2-5d-layers-are-planes-projected-through-a-camera.md)), and what titles use.

## What maps

| Tool | In the scene |
|---|---|
| `ImagePlane3D` | A layer with `3d`, that shows the composition its picture is |
| `Shape3D` that is a plane | A 3D `rect` of its colour, or of its texture |
| `Merge3D` | A 3D pivot that carries what it joins |
| `Transform3DOp` of each | `position`, `z`, `rotate-x`, `rotate-y`, `rotate`, `scale` and the anchors, each axis on its own |
| `Camera3D` | A `camera`, its `zoom` from the angle of view |
| `Renderer3D` | A composition of its own, of the renderer's size |
| Spheres, models, particles, materials, projections | Named, as now |

Turning in depth, order by depth and crossing planes need nothing new from the engine.

## What has to be known first

A guess at any of these puts every plane at a wrong size or place, so none of them is to be guessed.

1. **The view without a camera.** The files that draw nothing today have no `Camera3D`. Where the application then looks from, and how wide, is not in the files and was not found in its published manual.
2. **The unit.** Whether a plane is one unit wide or one unit high for each shape of picture, and the length `SurfacePlaneInputs.Width` counts in.
3. **The camera's usual values.** A file states only what differs: the angle of view, its axis, the film gate and how it fits the frame.
4. **The order of the three turns**, and where scale comes in it.
5. **The edges of a plane** seen at a slant: whether the renderer smooths them at its usual settings.
6. **Lighting.** Off unless a renderer asks for it. To be confirmed.

One original frame settles each: a plane with a border, a grid on it, still, then moved on one axis at a time, then turned on two. The projects at hand with a `Camera3D` and a render, if any, come first. A person with the application can make the rest in minutes.

## Steps

1. **Measure.** Own projects of planes, one per question above, each with its original frame. Write the constants down with their evidence. Gate: each constant predicts a frame it was not taken from.
2. **A second kind of picture.** The lowering passes a `Picture` between tools, which is flat. 3D tools pass a `Space`: planes, pivots and a camera, in units. Only `Renderer3D` turns one into a `Picture`. Gate: a flat `.comp` imports byte for byte as before.
3. **Planes and pivots.** `ImagePlane3D`, `Shape3D` planes, `Merge3D`, and their transforms with keys and expressions. Gate: own fixtures for each axis, and for a plane behind another.
4. **Cameras.** The camera a `Merge3D` or a renderer picks, and the view without one. Gate: the frames of step 1.
5. **Motion blur.** The renderer's own ([D408](../design/decisions/D408-each-tool-of-a-composition-of-nodes-blurs-its-own-motion.md)).

Steps 2 and 3 can be written before step 1. Nothing of them is to be turned on until step 1 is done, for a plane at a wrong size looks finished and is not.
