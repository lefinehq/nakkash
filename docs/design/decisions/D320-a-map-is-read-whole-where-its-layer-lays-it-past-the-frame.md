### D320. A blur or time map is read whole where its layer lays it past the frame

**Status:** accepted, 2026-12-21.

**Context.** `lens-blur`, `compound-blur` and `time-displace` read a map layer through a `LensMap`. The map is drawn on the frame's grid with the reading layer's transform, and is read at `transform · on_map(at)`. When the reading layer is moved, part of the map falls off the grid. Those pixels were clipped to clear black, which is level 0. [D296](D296-unclipped-off-frame-input-surfaces-for-displacement-map-and-set-matte.md) fixed the same clipping for `displacement-map` and `set-matte` by drawing such a map on a shifted canvas and recording its `origin`, but only for those two effects.

m593's light-flare transitions blur the frame with `lens-blur`. Its adjusting layer has no box, its anchor is (0, 0) and it sits at the comp's centre (960, 540). Its map is a frame-sized horizontal ramp. Drawn through that layer's transform, the map moved 960 px right and 540 px down, so only its top-left quarter stayed on the grid. That quarter was read under the frame's top-left quarter. Everywhere else read clear black and stayed sharp, while the reference blurs the whole frame.

**Decision.** The three lens-map readers take D296's shifted canvas. When their map's box, laid by the reading layer's transform, reaches past the frame (within the same 8192 px guard), the map is drawn on a canvas covering it, and its `origin` is recorded. `LensMap` carries the `origin`, and `LensMap::read_at` subtracts it when it reads the map. On the CPU that covers lens blur, compound blur and time-displace; on the GPU, the lens kernel's map affine.

**Why.** A map is a picture of the map layer. Where its reading layer happens to sit should not cut that picture. D296 already has this mechanism, and these readers share its input path. Only their sampling lacked the `origin`.

**What is verified and what is derived.** Verified by the raster test `a_blur_map_drawn_on_a_shifted_canvas_is_read_where_it_lies`: a boxless layer laid 30 px right reads a frame-sized map drawn from `origin` 30. Without `origin`, the halves of the map swap. Measured on m593 (with D319): the transition frame f0013 goes from 0.0274 to 0.0178 and f0005 from 0.0362 to 0.0304. The full corpus run is in the commit's event.

**Consequences.** A moved layer's lens-blur, compound-blur or time-displace map is read whole. A map that fits on the frame is drawn as before, with `origin` (0, 0).
