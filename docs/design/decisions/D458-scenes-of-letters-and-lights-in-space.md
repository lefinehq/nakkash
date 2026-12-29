### D458. Scenes of letters and lights in space

- **Context:** a composition of nodes may hold a scene: solid letters, lights and a camera, joined by `Merge3D` and pictured by `Renderer3D`. The import named such a scene and left it out, and so 11 of the 111 titles of [D457](D457-the-rest-of-the-titles-of-a-drp.md) with it. The rules below are read from projects made in the original application, each different in one setting, and from its own frames of them.
- **Decision:** a scene becomes a composition whose layers are in space.
  - **Units:** one unit of the file is half the zoom of its camera in px. Up and towards the eye count up there, so a scene is turned half round about the axis across. Without a camera the eye stands 2 units before the middle and sees 45° from the foot to the top.
  - **Letters** stand on the plane of the text and come towards the eye by `ExtrusionDepth`. A bevel goes on from there: the front keeps the outline of the letters, and the walls stand `BevelWidth` outside it. The edge of the back is bevelled the same way, behind the plane, unless `BackBevel` is 0. All of it grows with `Size`.
  - **Clear fronts:** letters whose front has no alpha show the inside of their walls and bevels through it. A wall is as bright from inside as from outside.
  - **Walls met from inside** are those of every outline, moved out point by point. Where an outline has a side shorter than that is far, the walls beside it cross and go on, and both are seen. From outside nothing shows of it.
  - **Lights** are ambient, directional, point and spot. A spot fades out past its edge over `PenumbraAngle`, by the cosine of the angle. `Decay` is none, linear or quadratic; the last two are whole at a distance of one unit, and brighter nearer than that.
  - **Materials** of the front and of the walls are apart, with highlights of a colour, a strength and an exponent.
- **How it is drawn:** any scene may use these. `extrude` takes a `text` layer, and a solid the rows `bevel-out`, `bevel-depth`, `bevel-back`, `side-specular-color` and `side-shininess`; a light has the falloffs `inverse` and `square-law` and the row `cone-spill`; a material has `specular-color`.
- **Limits:** the import names what it leaves out: textures of letters, reflections, shadows, and shapes other than letters, planes and cylinders.
