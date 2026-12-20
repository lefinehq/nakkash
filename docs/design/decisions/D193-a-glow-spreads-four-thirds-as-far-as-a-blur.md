### D193. A glow spreads four thirds as far as a blur

**Status:** accepted, 2026-12-19 (Fatih override for m774 and m803; after D236, m819 is also cleared).

**Context.** `glow` blurred its light as a Gaussian of 0.3 px per unit of its radius, the unit of `gaussian-blur`'s blurriness ([`SIGMA_PER_BLURRINESS`]). A project's Glow Radius maps to that radius one to one. On m756 (a neon title, radius 14 on a layer scaled 1.57) the reference's halo runs about 26 px past the strokes and ours about 16 px, brighter near the edge and gone sooner; the strokes and the drop shadow under them land within a pixel.

**Decision.** A glow's light spreads as a Gaussian of 0.4 px per unit of radius (`SIGMA_PER_GLOW_RADIUS`, 4/3 of a blurriness), in the plan and in the reach the renderer keeps for it, on the CPU and the GPU alike (both read the plan). The scene's radius keeps the number the project stores, so a template's glow reads the same in both. `gaussian-blur` and every other blur keep 0.3.

**Why.** 4/3 is the factor the legacy Gaussian Blur was measured to spread by against the current one (aep-evidence GB1); Glow is of the same age. Every glow radius of a sample scaled by 1.0, 1.3 and 1.5 against the references: 12 of 18 scored glow samples fall at 1.3, four hold, and most fall no further at 1.5 (m757 and m778 rise again). Measured with the change, 34 samples (every glow sample and the canaries) against the ledger, `content_error` all frames: m591 0.1215 → 0.0616, m801 0.0289 → 0.0175, m756 0.0560 → 0.0442, m786 0.0257 → 0.0198, m778 0.0232 → 0.0177, m567 0.1016 → 0.0933, m632 0.0675 → 0.0630, m550 0.0463 → 0.0450, m757, m846, m827, m843, m793, m613 better by less; no canary moves.

**Worse.** m819 0.0395 → 0.0420: its glowing layer should be cut to its title by CC Blobbylize, so our whole reflection glows red in its bright channel (already the exception in [D123](D123-a-glow-holds-each-colour-channel-against-its-threshold.md)), and a wider spread widens that halo; it is better at 0.8. m774 0.0508 → 0.0521: 22 unsupported (lens flares, light bursts, matte chokers) around its screen glows of radius 16 and 160. m803 0.0281 → 0.0282: 12 unsupported, among them five outer-glow layer styles.

**What is verified and what is derived.** Verified by a test: radius 10 plans a Gaussian of 4 px (`nakkash-raster` `a_glow_radius_spreads_four_thirds_as_far_as_a_blurriness`). Derived: that imported glows blur as one Gaussian at all; the reference halos fit one at 4/3 better than at 1, not exactly.

**Open before it lands.** `nakkash-engine` `landed_size` fails at a quarter with the fixture's glow 20 (2.96 % failing, mean 0.0022). Explained on 2026-12-19: it is not the glow's kernel. [`whole_scale`] draws a shrunk layer whole while any of its effects reaches less than `LANDED_REACH` (8 canvas px). At 0.3 the glow reached 4 · 6 · 1/4 = 6 px, so the card was drawn whole; at 0.4 it reaches exactly 8, so nothing keeps the card whole and it is drawn where it lands. Drawn landed at 1/4, the plain card with no effects already differs from the shrunk whole drawing on 0.64 % of the pixels (its edge coverage against a 4 × 4 box mean), and any glow (radius 0, 20 or 40, with or without the drop shadow) brightens those edges to 1.1–3.0 %. The fixture's glow is set to 15 (the same 6 px Gaussian it planned before) so the test still checks what it was written for; the edge amplification at a quarter is recorded here and not changed.

On the tip `ae7a1843` (2026-12-19), 34 samples (every glow sample and the canaries), base binary against this one, `content_error` all frames: m801 0.0289 → 0.0175, m756 0.0560 → 0.0442, m778 0.0232 → 0.0177, m786 0.0257 → 0.0198, m567 0.1016 → 0.0933, m632 0.0675 → 0.0630, m550 0.0463 → 0.0450, m757, m760, m793, m827, m846, m613 better by less. Worse: m819 0.0394 → 0.0418, m774 0.0491 → 0.0505, m803 0.0279 → 0.0280, and m591 0.0618 → 0.0623 (unscored, 237 unsupported; it was 0.1215 → 0.0616 on 2026-12-16, before other changes fixed most of its error).

**Consequences.** Hand-written scenes that set a glow radius glow wider by a third. Compatibility snapshots that draw a glow change.

[`SIGMA_PER_BLURRINESS`]: ../../../crates/nakkash-raster/src/blur.rs
[`whole_scale`]: ../../../crates/nakkash-raster/src/projected.rs
