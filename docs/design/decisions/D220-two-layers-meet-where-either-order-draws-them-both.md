### D220. Two layers meet where either order draws them both

**Status:** accepted, 2026-12-18.

**Context.** The fuzz relation `reorder` ([D103](D103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and.md)) trades two neighbouring root layers that blend normally, once the probe sees their drawings share no pixel, and expects the frame to stay as it was. The probe's ink of a layer was the pixels that change when it alone is hidden, in the order written. That misses every pixel where one layer covers the other: hiding the layer beneath changes nothing there. It also misses a layer drawn in the colour behind it. The fuzz loop found it in two rects (`2339a7f6215a`): a black 12x21 rect on the default black background, under a white 213x18 bar. Hidden, the black rect changes nothing, so its ink was empty and the pair counted as apart. Traded, it cuts a black hole into the bar.

**Decision.** An ink ask may name its first two layers `traded`. The probe then also draws the scene with those two layers trading places. A pixel is a layer's ink when hiding the layer changes that pixel in either order. `reorder` asks with `traded`, and trades only layers whose inks share no pixel on every candidate frame. The witness that a finding's layer is apart from another (`Witness::Apart`) still asks in the order written.

**Why.** It is sound for layers that blend normally. Say the two orders draw a pixel differently, and hiding A changes that pixel in neither order. Then both orders draw it as the scene without A does, which is the same in both orders, a contradiction. So such a pixel is in A's ink, and in B's by the same argument, and a pair seen apart in both orders draws the same traded. This needs one more frame drawn for the traded scene and one for each layer hidden in it.

**What is verified and what is derived.** Verified: the scene is fuzz case `relation-reorder-2339a7f6215a`, `fixed`. With the ink asked in one order, it reproduces. Unit tests: a grey square under a white bar, on a grey canvas, shows no ink in its own order and shares 8x4 pixels with the bar traded. An ink ask writes `traded` only when it is set. Derived: a pair whose drawings meet is now left untried where it was tried before, so `reorder` is tested on fewer scenes, and only where its rule holds.

**Consequences.** `reorder` no longer reports layers that cover each other as a broken relation. The probe protocol (`nakkash.Probe.1`) stays readable both ways: an ask without `traded` means what it meant.
