### D298. Add 3D perspective camera distance and rotation to `card-wipe`

**Context.** `card-wipe` previously projected its card grid flat onto the layer plane and ignored the source effect's virtual camera controls (`APC CardWipeCam-0030`, `-0032`, `-0034`, and `-0038`). Transitions that animate camera distance and yaw/pitch/roll rotation rendered at full unscaled 1:1 size without perspective foreshortening, leaving large border mismatches during the wipe (for example on corpus sample `m816`).

**Decision.**
- Add four optional numeric properties to `card-wipe` in `nakkash-format` and `nakkash-raster`, matching the `particle-world` camera property naming convention:
  - `camera-distance` (default `2.0`, range `0.05..=100.0`; `2.0` equals the focal length and produces an unscaled 1:1 projection),
  - `camera-rotation-x`, `camera-rotation-y`, `camera-rotation-z` (default `0.0`, degrees).
- Map `APC CardWipeCam-0030`, `-0032`, `-0034`, and `-0038` in `nakkash-import` to those four properties so static values, keyframes, and baked expressions carry through cleanly.
- In `distort::card_wipe`, intersect each destination pixel's camera ray with the rotated card plane (`R = R_z(rz) * R_y(ry) * R_x(rx)`) at depth `camera-distance` with focal length `2.0` before evaluating the card grid and per-card flip. When the camera is at its identity rest state (`camera-distance == 2.0`, all rotations `0.0`), skip ray intersection completely so existing flat `card-wipe` scenes draw bit-for-bit identically. Also skip the `completion <= 0.0` early return whenever the camera is non-identity.
- Add unit tests in `nakkash-raster`, update the `v1/card-wipe.json` compatibility scene and format snapshots, and document the new properties in `docs/design/scene-format.md`.

**Verification.**
- `nakkash-format` (912 unit + defaults + reference + example tests), `nakkash-raster` (`card_wipe` + `effect::` tests), and `nakkash-import` (528 unit tests) pass; `cargo clippy -p nakkash-format -p nakkash-raster -p nakkash-import --tests -- -D warnings` is clean.
- Corpus verification: `m816` improves `all content_error` `0.0402 -> 0.0343` (`-0.0059`) and `settled content_error` `0.0504 -> 0.0419` (`-0.0085`); flat `card-wipe` samples `m563` (`0.0102`), `m609` (`0.4619`), and `m616` (`0.1801`) are unchanged with zero regressions.
