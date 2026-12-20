### D192. A reference frame shows the scene frame a preview holds then

**Status:** accepted, 2026-12-19 (Fatih override).

**Context.** `diff` and `fidelity` compared reference frame `i` with the scene drawn at `start + i / fps`, the reference's own time, between the scene's frames when the two rates differ. The corpus references are frames of 59.94 fps previews, one every 30 (1.998 a second), of compositions at 30, 29.97, 25, 24, 23.976, 29 and 60 fps. A preview at another rate holds the composition's frames: of a 30 fps composition it shows each frame twice; of a 25 fps one, two or three times. So for every composition not at 29.97 fps the scene was drawn up to a frame away from what the reference shows. Under fast motion and motion blur this is most of the error: m570 (30 fps, 3D text zooming in with motion blur) matches the scene at 4.5 s in its reference frame at 4.5045 s, not at 4.5045 s.

Which frame a preview holds was measured from the previews themselves. Each preview's frame-to-frame differences mark where a new composition frame starts. Fitting `floor(n · fps · 1001/60000 + φ)` to them (frame `n` of the preview, `fps` the composition's rate) gives one phase per rate. At 25 fps it is φ = 0.458–0.462, the same on m552, m619, m737, m739, m740, m751 and m809 (every change matched on m552, m737 and m739). At 24 fps it is φ = 0.440–0.441, the same on m566, m613, m845, m846 and m847. A 1001/60000 step fits; 1/60 does not. Two kinds of fault were not counted. In several previews frames 249–251 each change: a one-frame glitch, never a reference frame. m619's preview starts at composition frame 1: its references match frames 38, 64 and 214 where the rule gives 37, 63 and 213. With that sample's start moved to 0.04 s, it measures 0.0379 against 0.0463 at the ledger.

A first version (the frame at or before the time, φ = 0) helped 79 samples and hurt 21, mostly at 25 fps, where every odd reference frame lies 0.51–0.74 of a frame into a composition frame and the preview already shows the next.

**Decision.** A reference frame at time `t` is compared with scene frame `floor(t · fps + 0.45)`, drawn at its start (`shown_time`, `FRAME_LEAD`), the root composition's frame rate deciding the frames. Any phase from 0.4375 to 0.4625 picks the same frames for every corpus rate; 0.45 sits between the two measured ones. A reference at the scene's own rate keeps its frames, also at a rounded stored rate (29.970001 for 30000/1001).

**Why.** It is what the previews show, measured from their own frames, with no per-sample setting. The rejected alternatives:
- Drawing at the reference's own time: what the previews show disproves it.
- The frame at or before (φ = 0): it misses the odd 25 fps references.
- The nearest frame (φ = 0.5): it is worse on m737, m740, m750 and m751.
- A lead of 1.1 preview frames (18.35 ms): it fits 24 and 25 fps, but at 60 fps it moves m812 from 0.0164 back to 0.0362.

On the 72 samples at 23.976, 24, 25 and 29 fps, the sum of all-frames content error is 11.796 drawn between frames, 11.781 at or before and 11.746 with φ = 0.46.

**What is verified and what is derived.** Verified by tests:
- `reference_frames_show_the_scene_frame_at_or_before_their_time`: a 20 fps reference of a 10 fps scene that shows each frame twice matches exactly, and one drawn between frames no longer does (`nakkash-engine`).
- `a_reference_time_shows_the_scene_frame_it_leads_into`: `shown_time` on a frame, between frames, well before the next, a 25 fps preview frame 0.56 into a frame, a 60 fps scene, past the half of a frame, at a rounded rate and with no rate.

Measured on the full corpus against the ledger (`verify-claude-d192b-full.txt`): 82 scored samples better, among them m555 0.634 → 0.018, m738 0.358 → 0.126, m570 0.056 → 0.035, m812 0.036 → 0.016, m784 0.023 → 0.007, m848 0.015 → 0.009 and m839 0.017 → 0.010. Frames over the floor go from 500 to 581 of 2092. Ten scored samples are worse, the largest m751 at +0.0054:
- m619 is its preview's start offset.
- m751 matches frame 112 at its tenth reference, where its preview gives 113.
- m546, m569 and m787 are sampled at 3.53 and 2.61 a second, not 1.998.
- m778, m785, m797, m801 and m847 move by 0.0001–0.0009.

Derived: that every corpus preview holds frames with the same phase; it is measured on 24 and 25 fps previews and follows for 30, 29.97 and 60 fps, where any phase below 0.88 picks the frame at or before for the corpus's reference times.

**Consequences.** Samples whose compositions are not at the reference's rate move, most toward the reference. Records and reused frames from before this change are drawn again, since their times differ. `nakkash diff --fps` documents the rule. A nested composition at another rate is not changed by this. m619's manifest start is a corpus note: 0.04 s, not 0.
