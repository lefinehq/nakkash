### D285. Extended particle animations, polygon and lens shapes, and inherit-velocity

**Context.** The 2D `particles` effect only supported `explosive` and `direction` animations and five basic shapes (`faded`, `disc`, `bubble`, `line`, `star`), leaving projects using vortex, twirl, fire, or sideways-jet physics, motion/tri/quad/cube/lens shapes, or producer velocity inheritance (`CC Particle Systems II-0011`) with unsupported gaps.

**Decision.** Append the remaining physics animations (`twirl`, `twirly`, `vortex`, `fire`, `jet-sideways`), polygon and lens shapes (`motion-polygon`, `tri-polygon`, `quad-polygon`, `cube`, `lens-convex`, `lens-concave`), and the `inherit-velocity` parameter to `particles`, keeping all existing choice indices and defaults intact. Map the corresponding `CC Particle Systems II` menu codes and `CC Particle Systems II-0011` onto them.

**Consequences.** Existing `particles` scenes render identically; imported `CC Particle Systems II` layers using swirl/vortex/sideways animations, polygon/lens shapes, or velocity inheritance now import cleanly without unsupported items.
