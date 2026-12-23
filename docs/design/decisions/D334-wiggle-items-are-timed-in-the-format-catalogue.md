### D334. Wiggle items are marked timed in the format catalogue

**Status:** accepted, 2026-12-23.

**Context.** The fuzz relation `still-blur` checks that turning `mblur` on for a layer that does not move over the shutter produces identical pixels ([D211](D211-motion-blur-blurs-motion-only.md)). Repro `5b4c8c7be2f4` is a shape layer with `wiggle-paths: 1` and a `gradient-fill` over 10 frames; at frame 9, turning `mblur` on changed a pixel by 1 level.

`wiggle-paths` ([D266](D266-wiggle-paths-displaces-subdivided-shape-vertices-over-time.md)) subdivides and displaces outline vertices smoothly using the layer's local time scaled by `wiggles` (default `2` per second), with no animated property needed. Because `wiggle-paths` was declared `timed: false` in `nakkash-format`, `still_blur` treated the layer as stationary. Auditing every item table (`SHAPES`, `EFFECTS`, `ANIMATORS`, `SELECTORS`, `PART_KINDS`, `STOPS`, `PINS`, `FINISH`, `MASKS`) for items that read layer time without animated properties found one other omission: the `wiggly` text selector (`SELECTORS`), which wanders each part's choice over time at `wiggles` per second (default `2`).

**Decision.** Set `timed: true` on `wiggle-paths` in `SHAPES` and on `wiggly` in `SELECTORS` in `crates/nakkash-format/src/item.rs`, update `ItemKind::timed`'s documentation to cover modifiers and selectors alongside effects, and regenerate the scene catalogue snapshot.

`nakkash-engine`'s `render/mod.rs` keeps checking `item.kind.timed` on `frame_node.fx` only ([D057](D057-motion-blur-samples-a-layer-motion-over-the-shutter.md), [D211](D211-motion-blur-blurs-motion-only.md)), so adding an effect such as `add-noise` to a wiggling shape does not smear per-frame effect noise across shutter moments. Shape layers without effects already redraw at each shutter moment and blur `wiggle-paths` motion, while staying bit-exact through `node_identity` when `wiggles` is `0`.

**Consequences.** `still_blur` already inspects `kind.timed` generically via `tree::under_layer`, so it now skips layers containing `wiggle-paths` or `wiggly` (and any layer parented to one). Repro `5b4c8c7be2f4` is recorded as fuzz case `relation-still-blur-5b4c8c7be2f4` with status `fixed`. Existing rendered pixels and corpus scores are unchanged.
