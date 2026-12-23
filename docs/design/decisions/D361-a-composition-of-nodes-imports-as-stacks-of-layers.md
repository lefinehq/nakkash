### D361. A composition of nodes imports as stacks of layers

- **Decision:** the layered project of [D350](D350-every-format-reads-into-its-own-model-and-maps-through-one.md) is made from a composition of nodes ([D360](D360-node-compositions-are-read-as-data.md)) by following its wires back from each output (`crates/nakkash-import/src/nodes/layers.rs`):
  - An output, a `Saver` or `MediaOut`, becomes a composition; without one, the last tool that nothing uses does. A merge puts its foreground over the layers of its background, so a chain of merges is one stack. A picture that several tools use is made once, as a composition each of them shows.
  - A transform is the transform of its layer. The next ones after it are null layers that one hangs from, so a chain of them stays exact and sharp.
  - Shape tools become the contents of one shape layer: rectangles and ellipses stay what they are, the others are paths.
  - A segment of a spline is a cubic in time and value, as the model's eases are, so keys carry over. Where one ease cannot state how a value moves (two sides of an outline that ease apart, a point that goes along a path past its points) it is keyed at every frame.
  - The inputs a macro publishes become slots, where one property follows them.
  - One function reads every input (`Lowering::read`), and there alone is it known that an expression computes one. It names the expression in the report and uses the value stored beside it; since [D362](D362-one-line-expressions-of-a-composition-of-nodes-are-evaluated.md), only for those that are not evaluated.
  - Whatever is not carried over is named in the report with its tool: a tool without a counterpart, whose input goes through as it is, and every input that a tool states and nothing read.
- **Why:** layers are what a scene edits and what every other format maps through. A graph kept as a graph would need a second engine; a graph drawn to pixels would not be editable.
- **Evidence:** nothing about the format's defaults and units is published in a form we could take, so each was derived:
  - Shapes, their units, joins, caps, order and written-on outlines, the keys' curves: from an openly licensed (MIT) converter for these files whose authors test it against the original application. Checked by our own measurement on eight compositions with original frames.
  - Where a file leaves the frame out: 1920x1080 at 30 frames a second. Of 303 openly licensed files, those that state a size or a rate never state these, and a file leaves out what is as by default. The report names a rate or length that was assumed.
  - A key on a path is placed by length: in the paths at hand, each keyed share equals the arc length up to its point to four digits.
  - A transform turns and sizes about its pivot, then moves by how far its centre is from the middle; `StepIn` holds the value before a key. Both are read from files that only make sense so, and are not yet checked against an original frame.
- **Bounds:** wires are followed 300 tools deep, a file becomes at most 100,000 layers and a million keys made frame by frame; past them, the report says what was left out.
- **Not now:** masks, text and picture effects, which are named; 3D, particles, modifiers other than splines and paths.
