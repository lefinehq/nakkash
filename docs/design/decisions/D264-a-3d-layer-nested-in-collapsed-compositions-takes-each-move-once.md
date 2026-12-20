### D264. A 3D layer nested in collapsed compositions takes each move once

**Status:** accepted, 2026-12-20.

**Context.** A collapsed composition's 3D layers are seen through the camera of the canvas it sits in ([D58](D058-2-5d-layers-are-planes-projected-through-a-camera.md)). `joined` in [`render`](../../../crates/nakkash-engine/src/render/mod.rs) gives each of them a plane: their place in the outer space, through the outer camera, mapped back into the coordinates of the group the composition layer's transform moves. That map undid only the composition layer's own transform. One level deep that is the whole move. Two levels deep it is not. A collapsed composition inside a collapsed composition is drawn under both layers' transforms, and its own plane already carries the outer map. Its layers' planes undid only the inner transform, so they took the outer composition layer's move a second time.

m604 shows it. A 1920 × 920 text composition is collapsed in a 1920 × 920 animation composition, which is collapsed in a 1920 × 1080 scene and laid 80 px lower than its middle (anchor y 460, position y 540). The card frame, one level deep, drew in place. The title and subtitle, two levels deep, drew 80 px lower. "mixkit.co" fell below the card's matte and was not drawn at all. `nakkash at` placed all of them where the reference has them, because only the drawing was wrong.

**Decision.** In `joined`, a node's back map is its own transform's inverse after the map its plane already carries: the plane times the inverse of its plane seen straight through the camera (`to_canvas_group`). That map is the identity for a node of the canvas itself, so one level of collapse draws exactly as before. A node with no space or plane (a flat node), or with a map that is not finite (a plane seen edge on), also keeps the identity.

**Why.** Each composition's move is applied once, by the group its transform makes. The plane must therefore be read in the coordinates of the innermost group, which means undoing every move between it and the canvas, not only the last.

**Consequences.** m604 all frames 0.0554 → 0.0512, and 3 → 6 of 9 frames pass over the floor. The settled frames are unchanged at 0.0492: they show photos and videos the sample does not ship, drawn as placeholders. A pixel test (`a_3d_layer_in_nested_collapsed_comps_takes_each_move_once`) holds the nested card where the same card one level deep draws, both resting and with the inner layer moved.

A flat composition layer inside a collapsed 3D composition is not changed. `joined` gives it no plane, and it is still drawn without the outer camera.
