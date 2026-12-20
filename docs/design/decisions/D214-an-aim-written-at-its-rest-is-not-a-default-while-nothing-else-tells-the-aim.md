### D214. An aim written at its rest is not a default while nothing else tells the aim

**Status:** accepted, 2026-12-17.

**Context.** A camera or a light aims at a point when it writes `target` or `target-z`, or animates one of them. Neither the value nor which row it is matters: a written row alone tells the aim. Compacting a scene ([D91](D091-an-agent-fills-a-template-through-a-pinned-instance-a-brief.md)) leaves out every row written at its fixed rest, and `target-z` rests at 0. A camera or light whose aim was told only by `target-z: 0` lost the aim when it was compacted. It then looked along its own axis, not at the point. `nakkash compact` caught this, because it proves each row before leaving it out and kept `target-z`. The compaction in the library did not catch it, and other callers use that compaction too. The fuzz relation `roundtrip` (compact, split, flatten) reported it three times: a directional light lighting a sphere (`75545a80982d`), a moving camera seeing a 3D rect (`b791b3d2e023`), and calibration seed 133 (a moving camera seeing a 3D shape layer).

**Decision.** When it leaves out defaults, the compaction keeps the first aim row written at its rest if no other row tells the aim. A row tells the aim when it is an aim row written away from its rest (`target`, whose rest is the layer's own place, is never at a fixed rest) or an animated aim row. Such a kept row is not listed as a default row either, so the command no longer has to prove it.

**Why.** The meaning of the aim is held by the format's grammar, so the compaction should know it, not find it out by trying. One written row is enough to keep the aim, so only one row is kept. A `target-z: 0` beside a written `target` still goes, because the aim does not depend on it.

**What is verified and what is derived.** Verified: the fuzz cases `relation-roundtrip-75545a80982d`, `relation-roundtrip-b791b3d2e023` and `relation-roundtrip-133` are now `fixed` and replay. `an_aim_written_at_its_rest_stays_while_nothing_else_tells_the_aim` checks a light and a camera aimed only by `target-z: 0`. `an_aim_at_its_rest_is_left_out_when_another_row_tells_the_aim` checks a written `target` and an animated `target`. Derived: no other row of the layer registry is read by whether it is written. The validator reads only `target` and `target-z` that way, so no other row needs this rule.

**Consequences.** Every compaction now keeps a camera's or a light's aim. `nakkash compact` reports one fewer kept default for such scenes, because the row is no longer a default.
