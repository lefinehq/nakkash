### D238. Legacy box blur maps to `box-blur`

**Status:** accepted, 2026-12-19.

**Context.** Projects created before the rewritten fast box blur carry `ADBE Box Blur` (legacy Box Blur) alongside newer projects' `ADBE Box Blur2` (Fast Box Blur). Its binary parameter definitions (`LIST:EfdG` in corpus sample `m840`) define the exact same four parameters in the same order: `-0001` Blur Radius, `-0002` Iterations, `-0003` Blur Dimensions (`Horizontal and Vertical | Horizontal | Vertical`), and `-0004` Repeat Edge Pixels (with `-0000` layer source and `ADBE Force CPU GPU` ignored).

**Decision.** Map `ADBE Box Blur` in `nakkash-import` directly to the existing `box-blur` effect with the same parameter rows and units as `ADBE Box Blur2`.

**Why.** Both effects share the same parameter layout and box-blur semantics (`radius`, `iterations`, `dimensions`, `edges`). Mapping `ADBE Box Blur` removes the unsupported gap without adding a duplicate effect kind to the scene format.

**What is verified and what is derived.** Verified by unit test `legacy_box_blur_maps_radius_iterations_and_settings` in `nakkash-import` and targeted fidelity on `m840` + 10 canaries: `ADBE Box Blur` unsupported count drops `1 → 0`, `m840` `all content_error` improves `0.0039 → 0.0038` (`failing 2.78% → 2.56%`), with zero `content_error` regressions.
