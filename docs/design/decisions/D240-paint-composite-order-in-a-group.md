### D240. Shape paints may composite above earlier paints in their group

**Status:** accepted, 2026-12-19.

**Context.** Within a shape group, items are listed top to bottom: by default, each later paint (`fill`, `stroke`, `gradient-fill`, `gradient-stroke`) draws underneath earlier paints in the same group (`ADBE Vector Composite Order = 1`, Below Previous in Same Group). Projects such as `m716` set `ADBE Vector Composite Order = 2` (Above Previous in Same Group) so a later paint draws over earlier paints in its group without changing outline reach.

**Decision.** Add the `composite` setting (`below | above`, default `below`) to `fill`, `stroke`, `gradient-fill`, and `gradient-stroke` in `nakkash-format`, map `ADBE Vector Composite Order` to `composite` in `nakkash-import`, and in `nakkash-scene`'s `Walk::group` record `group_start = self.paints.len()` at group entry: paints with `composite == "above"` insert at `group_start` (top of the group's paints in top-first order, hence drawn over earlier paints in that same group once reversed back-to-front), while `below` pushes at the end as before.

**Why.** Recording `group_start` per `Walk::group` call scopes `"above"` strictly to earlier paints in the same group (leaving sibling groups above it in front, and handling repeaters naturally since each copy walks its own group) with zero extra passes or allocations.

**What is verified and what is derived.** Verified by unit tests in `nakkash-scene` (`a_paint_with_composite_above_draws_over_earlier_paints_in_its_group`, including nested groups) and `nakkash-import` (`paint_composite_order_maps_below_and_above`), compatibility scene `paint-composite.json`, and targeted fidelity on `m716`: `drawing over earlier paints` unsupported drops `2 → 0` (bringing `m716` to `unsupported 0`) with zero regressions.
