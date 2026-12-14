### D164. An arm drawn over the body is found by segmenting the torso

- **Decision:** `nakkash trace figure.png --rig` (`nakkash_trace::rig::rig_with`) looks for arms that the figure's outline does not show, an arm across the body or hanging down its side, when [D141](D141-a-traced-figure-is-split-into-rig-parts-along-its-medial.md)'s medial axis finds fewer than two. It segments the torso part, with a local segmentation model when one is given, else with the torso's own ink regions, and says which one ran (`Rig::segmentation`; `--segment auto|model|ink|off`, default `auto`).
- **Seeds.** The torso part is cut into its regions as the trace classed them ([D125](D125-a-raster-picture-is-traced-into-shared-boundary-colour.md)): 4-connected pixels of one fill, ink apart. The largest is the body. Every other region deep enough to hold a disc of the ink's line width (a third of the widest band taken as ink) is a seed, the 32 largest at most. A seed's prompt is a point at its deepest pixel, and the body's deepest pixel as a point off it.
- **Masks.**
  - **Ink regions** (no model): a seed's mask is its own region.
  - **A model** (`Segment`, one call with every prompt): its mask for the prompt, within the torso part. A mask that holds the body's point, or more than half of the body, is the body and is dropped. In the CLI the model is SAM 2.1's graphs, `segment.video` in the model lock ([D87](D087-an-object-matte-is-its-segmentation-refined-at-its-edge.md)), run on the still by `Segmenter::still`: the picture is encoded once, then each prompt is decoded on its own with no memory, as a clip's first prompted frame is. The logits are upsampled to the picture as a matte's are and cut at 0.
- **Groups.** Masks that overlap, or come within half a line plus 1.5 px of each other (across an ink line: a sleeve and its glove), are one group, by union-find over the boundary of their nearest-mask diagram. A group's shape is its masks. For ink regions the shape also takes the ink within a line plus 1.5 px, since a region stops at its ink and the arm is drawn above the body. A model's mask holds its outline already.
- **Arms.** A group is an arm when:
  - its own medial axis (D141's thinning and pruning over the group's distance transform) has a longest path at least 4 of its median half-widths long;
  - one end of that path meets the figure's outline (its disc within a line plus 1.5 px of the outside) above the pelvis: the shoulder;
  - the other end lies inside the figure (a hand on the body), or meets the outline too but lies lower than the shoulder by at least half the path's length (an arm hanging down the side). A band across the body, such as a belt, meets the outline at both ends at one height and is not an arm.

  Its side is the side of the shoulder from the figure's centre. It is taken only for a side the axis left without an arm, the longest group per side.
- **Parts.** From the shoulder, the wrist and the elbow are placed along the group's path by D141's rule, from a root given rather than found by the trunk's taper: the wrist where the colour changes from 40 to 95 % of the way, else where the path turns, else where it is narrowest; the elbow halfway. The group's pixels go to upper arm, forearm and hand by the power diagram of its own axis's discs, as D141 gives a figure's pixels. The three parts hang from the torso, are drawn above everything before them, and are IK chains like any arm.
- **The torso under the arm.** The pixels the arm took are completed in the torso's crop with the colour of the torso's nearest own pixel that is not ink, with no ink rim, as a cap is. The arm can then swing away without a hole. `--no-caps` leaves this out as it leaves the caps.
- **Determinism and memory.** Seeds, groups and ties go in index order, so a picture gives the same scene each time (a test pins it). The search holds 24 bytes a pixel, plus a byte a pixel for each of a model's masks (`OVER_BYTES_PER_PIXEL` = 56), on top of the rig's, and is refused over the memory budget. It runs only when an arm is missing, and the model is not opened unless it runs.
- **Why:**
  - **The torso, not the whole picture.** An arm the outline shows is D141's. Asking only about the torso's regions keeps the question small (a few prompts) and the answer bounded by the part it is taken from.
  - **Seeds from the picture's own regions.** A segmentation model needs a point to ask about, and a grid of points (as automatic mask generation does) asks hundreds of questions about a flat drawing whose edges the trace already knows. The regions are where something is drawn over the body. The model then decides how far that something reaches, past an ink line that stops short.
  - **The model when it is there, not always.** The models are not shipped; they are fetched or imported into the store ([D80](D080-learned-models-run-in-a-bake-never-in-a-render.md)). On a drawing whose arm is closed off by ink, the ink regions give the same arm: on the synthetic figures below the two agree to within 0.01 IoU. The model helps where no line closes the arm off from the body. So the deterministic path is the default answer and the model is a better one where installed. The output says which one ran, so a scene can be traced again the same way.
  - **Groups across an ink line.** A glove, a cuff or a hand is its own region: an arm is several regions an ink line apart, never one.
  - **The shape's own axis.** An arm over the body has no branch on the figure's axis. On its own shape it has one, and D141's joints and power diagram then apply unchanged, so arms found either way are cut alike.
- **Rejected:**
  - **Segmenting every part with the model** (SAM prompted at each limb). D141's rejection stands: a joint is not an edge, and a model gives the sleeve, not the elbow. The model is used here for what it does well, the extent of a thing drawn over another.
  - **A grid of prompts over the torso.** Many decodes and duplicate masks to merge, for the regions the trace already has.
  - **Requiring the model.** It is not in every store, and D141's rig must keep working without one.
- **Measured** on synthetic figures drawn by nakkash (400 × 500; tests `rig::over::tests`). Each has a truth map of which part each pixel was drawn as. "Limbs" is the share of the figure's pixels given to the right limb (torso, head, each arm, each leg). "Arm IoU" is the mean IoU of the upper arm, forearm and hand drawn over the body. Before is D141 alone (`--segment off`), after is the ink regions. The model column is a stand-in that answers each prompt with the drawn arm under its point, as a model that sees the arm would; no model files are on the machine this was measured on.

  | figure | limbs before → after (model) | arm IoU before → after (model) | parts |
  |---|---|---|---|
  | right arm across the body | 0.869 → 0.993 (0.993) | 0.000 → 0.919 (0.921) | 11 → 14 |
  | left arm across the body | 0.868 → 0.993 (0.993) | 0.000 → 0.929 (0.930) | 11 → 14 |
  | both arms hanging down the sides | 0.769 → 0.995 (0.997) | 0.000 → 0.897 (0.908) | 8 → 14 |
  | arm across, with a pocket and a belt | 0.869 → 0.993 (0.993) | 0.000 → 0.919 (0.921) | 11 → 14 |
  | arm across, no ink at the armpit | 0.869 → 0.869 (0.993) | 0.000 → 0.000 (0.921) | 11 → 11 (14) |

  Swinging the arm 60° either way through its IK target leaves at most 4 px bare where it lay with the torso completed, over 200 without. The search costs about 0.5 % of the rig's CPU time on these figures (6.02 → 6.04 s user, debug build) and 36 → 39 MB peak.
- **Not yet:**
  - **SAM 2.1 on real drawings.** The model path is tested through the `Segment` trait and `Segmenter::still` on fake graphs. It is not measured on the frog study's posed frames, since the model files were not in the store. That measure is next.
  - **Crossed arms, or a hand past the far side.** Two arms that touch make one group meeting the outline at two shoulders, and it is refused. An arm whose hand reaches out past the body leaves a stub D141 takes for an arm.
  - **Legs over each other**, and which limb is behind (D141's open question).
  - **Grouping by nearness alone.** A pocket an ink line from a hand joins its arm.
