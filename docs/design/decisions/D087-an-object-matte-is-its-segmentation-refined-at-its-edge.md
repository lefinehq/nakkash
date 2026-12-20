### D87. An object's matte is its segmentation refined at its edge

- **Decision:** a `cutout` is baked in three stages.
  1. **Segment.** The video segmenter (`segment.video`) finds the object from the prompts and propagates it through the clip. Its memory of past frames is kept in Rust, as the reference implementation keeps it: the prompted frames first, then up to six frames before, then up to sixteen object pointers, each memory rounded to bfloat16 when stored. Every prompted frame conditions the whole clip; propagation runs forward from the first prompted frame to the end, then backward from it to the start, both reading one memory. Masks are the 256² logits, upsampled to the clip's size.
  2. **Refine the edge.** The edge matting model (`matte.edges`) runs on a crop around the object (its box over two frames either side, with a fifth of its size and 16 px around it), at 1024². Only the band of 12 px either side of the segmentation's edge takes its alpha, and only on frames where its mask, gated by the segmentation, agrees with the segmentation at an IoU of at least 0.9. Elsewhere the segmentation's probability stays. Band and agreement are settings (`band`, `agree`).
  3. **Smooth**, only when asked (`smooth`): the flow model (`flow.dense`) carries the previous frame's matte onto the current one where the flow is consistent both ways, and blends the two by a weight that falls with their difference.
  `edges` picks `refine` (the three stages, the default), `hard` (the segmentation's mask) or `soft` (its probability).
- **Why:**
  - A salient-object matte run on the whole frame takes whatever stands out: a passing skateboarder instead of the product (IoU 0.11), the hands with the phone, the laptop around its screen. The segmenter never lost the object (worst-frame IoU 0.95 to 0.99 on three shots) but its edges are soft.
  - Refining only the band where the two agree cut hair SAD by 26 % and its dtSSD by 45 %, tied on fur, and costs a little on a hard-edged product (SAD 7.7 against 6.2). When the refiner disagrees, the matte is the segmentation, so it is never worse than the segmentation by more than the band ([evidence](../../research/2026-11-19-learned-models.md#mattes)).
  - Cropping raises the refiner's resolution; it does not fix its choice, which is why the band and the agreement test stay.
  - Smoothing by flow lowered flicker only by lagging (above), so it is never the default.
  - Treating every prompt as an initial conditioning frame makes the result a function of the scene, not of the order a person clicked in.
- **Not now:** several objects in one cutout; prompts from text; checkpoints of the memory for partial re-bakes.
