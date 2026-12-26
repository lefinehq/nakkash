### D436. A light is not measured by the layout rules

**Status:** accepted, 2026-12-26.

**Context.** Running `nakkash fuzz calibrate --relation fix-clears --seeds 200` on `7f332a2f` found 4 violations across 200 seeds (`19, 117, 167, 181`), all on `ContentState::Light` layers placed off the canvas:

- Seed `19` (`point` light with `orient: [-120, -158, 86]`, reduced to `relation-fix-clears-light-19`): `E offscreen l1 0-10f` emitted `fix: l1 at="187.75 258.25"`, leaving `E offscreen l1 0-10f +46px; fix: l1 at="327.89 236.7"`.
- Seed `117` (`ambient` light parented to `l0` with `orient: [-71, 62, 167]`): `fix: l2 at="12.44 -53.87"` left `E offscreen l2 16-16f +70px`.
- Seed `167` (`directional` light with `rotate-x: -11, target-z: 0`): `fix: l2 at="center -347.27"` left `E offscreen l2 1-3f +492px`.
- Seed `181` (`directional` light with `z: 0, target-z: 0` under `l1`): `fix: l2 at="-63 218.23"` left `E offscreen l2 0-0f`.

In [D102](D102-a-fix-line-applies-as-printed-and-clears-its-finding.md) (`relation-fix-clears-camera-458`), cameras were excluded from `offscreen` and `unsafe` because a camera draws nothing and its world transform holds its 3D turn, which the 2D fix computation treats as a parent transform. Lights share the same property in `nakkash-scene` (`space::camera_matrix` and 3D orientation), yet `crates/nakkash-query/src/rules/mod.rs::draws` only excluded `Pivot`, `Bone`, `Camera`, and `Audio`, omitting `Light` and `Filter`. Meanwhile `nakkash-scene/src/rect.rs` and `nakkash-format/src/validate/finish.rs` already classify all six kinds (`Audio`, `Pivot`, `Bone`, `Camera`, `Light`, `Filter`) as drawing nothing.

**Decision.** Replace the `!matches!` exclusion list in `crates/nakkash-query/src/rules/mod.rs::draws` with an exhaustive `match` over `ContentState`, returning `true` for `Text`, `Rect`, `Shapes`, `Comp`, `Image`, `Video`, and `Sphere`, and `false` for `Audio`, `Pivot`, `Bone`, `Camera`, `Light`, and `Filter`. Leave `visible` and craft rules (`judder`, `easing`, `crowd`) unchanged so moving rigs and non-drawing parents keep their existing checks.

**Why.** A light and a filter layer draw nothing of their own, so their placement cannot be cut by the canvas or title-safe edge. Making `draws` exhaustive keeps `nakkash-query` aligned with `nakkash-scene` and `nakkash-format` and ensures the compiler requires any future `ContentState` variant to declare explicitly whether layout rules measure it.

**Consequences.** Rendered pixels and corpus fidelity are unchanged. `offscreen` and `unsafe` no longer report lights or filter layers, and `relation-fix-clears-light-19` is added with status `fixed` (confirmed reproducing as `open` before this change, reduced from seed `19` per [D103](D103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and.md)). Re-running `nakkash fuzz calibrate --relation fix-clears --seeds 200` drops violations from `4` to `0`.
