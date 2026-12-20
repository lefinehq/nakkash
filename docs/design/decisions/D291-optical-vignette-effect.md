### D291. Optical vignette effect (`CS Vignette`)

**Context.** Projects using `CS Vignette` darken (or brighten) corners radially around a centre point using a virtual camera angle of view and optional highlight preservation.

**Decision.** Add the `vignette` effect with `amount`, `angle-of-view`, `center`, and `pin-highlights`, applying optical `cos^4(theta)` lens falloff around `center` scaled by `amount` with highlight preservation. Map `CS Vignette` onto it.

**Consequences.** Vignette overlays import and render natively without unsupported gaps.
