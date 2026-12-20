### D221. A particle producer's radius is ten px a unit

**Status:** accepted, 2026-12-18.

**Context.** The import turns the particle effect it reads as `particles` into px and seconds by factors read off the corpus ([D110](D110-line-and-star-particles-and-the-particle-speed-read-off-m827.md)): 120 births a second per unit of birth rate, 800 px a second per unit of velocity, 100 px per unit of size. The producer's two radii were taken as px, one to one. m827's logo reveal is a producer of radius 50 by 50 with velocity 0 at the centre of the frame, shown through the logo's alpha. We drew it as a 100 px disc of particles, so only the middle of the `x` lit. In the reference every letter of the 910 px wide logo is full of particles from the first frame it shows.

**Decision.** The radii are 10 px a unit (`CC_RADIUS`), like the other factors a constant of the import. A project's default, 3 units, becomes 30 px. The scene's `radius-x` and `radius-y` stay in px.

**Why.** Three measures on the references agree, and none fits one to one:
- **m827, the reveal.** With velocity 0 the particles stay where they are born. The logo's brightness at its ends (450 px from the centre) is 0.8 to 1.0 of its brightness at the centre on f0012 and f0018, so births reach past 450 px across and 145 px up and down. One to one they reach 50.
- **m827, a young burst.** The burst at (1168, 664) at age 0.17 s is a filled disc in the reference. Drawn one to one, its particles are all born within 3 px and travel 42 to 126 px, which leaves a hole 39 px across in its middle. At 30 px the hole fills. D110 already saw that bursts younger than 0.3 s are larger in the references than its speed fit (60 px at 0.04 s against 27 px). A 30 px producer accounts for that difference without the two-frame head start D110 rejected.
- **m563, two comets.** Radius 8 by 4, velocity 856, resistance 20.7 (a reach of 41 px). On f0003 the reference's two comets are 133 and 174 px tall at half their peak brightness. Scaled 1, 5, 10, 15 and 20 times, ours are 156/162, 158/168, 137/176, 145/207 and 150/201. Ten fits both.

**What is verified and what is derived.** Verified: a unit test of the import (radius 5 by 2.5 becomes 50 by 25 px). Fidelity on this Mac, the nine samples whose scenes draw particles (m549, m551, m563, m774, m787, m803, m827, m845, m846) and the canaries, before and after: m827 all 0.0385 → 0.0376, settled 0.0378 → 0.0367; m787 0.1892 → 0.1890; m803 0.0281 → 0.0279; m563 all 0.0165 → 0.0162, settled unchanged; m846 0.0774 → 0.0772; m845 0.0188 → 0.0189; m549, m551 and the canaries unchanged. Derived: the factor is fitted on 1920 by 1080 compositions only, so whether the unit is a px or a share of the layer is not settled.

**Consequences.** The particle samples are still far from their references. The reveal lights the whole logo but is dimmer and sparser than the reference. That is D110's open birth-rate gap: the references hold 10 to 20 times more particles per burst than the scene, and with births spread over a wider ellipse it now shows as density rather than position.
