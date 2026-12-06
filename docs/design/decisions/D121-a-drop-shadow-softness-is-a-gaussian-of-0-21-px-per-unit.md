### D121. A drop shadow's softness is a Gaussian of 0.21 px per unit

- **Decision:** `drop-shadow`'s `softness` blurs the shadow by a Gaussian whose standard deviation is 0.21 px per unit (`SIGMA_PER_SOFTNESS`), where it took a blur's 0.3 per unit of blurriness (`SIGMA_PER_BLURRINESS`). Its reach follows.
- **Why:**
  - Swept over the corpus samples whose drop shadows have a softness, from 0.15 to 0.30 per unit: with shape layers' effects run after their transform ([D120](D120-a-collapsed-shape-or-text-layer-runs-its-effects-after-its.md)), 16 of the 17 that move are closest to the reference renders at 0.18 to 0.24, most at 0.21, about 0.3 / √2.
  - Alone it cannot land: m556 and m548 are drop shadows on scaled shape layers whose softness fits only once those layers' effects run after their transform (measured alone on `development` 2a85a9d8: m556 54.47 → 57.76 %, m548's error 0.19997 → 0.21561). It lands with D120 and [D116](D116-a-glow-blur-or-shadow-draws-past-its-layer-box.md) as one change, measured under D120, which supersedes #395, #403 and #404.
- **Not now:** a softness that depends on the shadow's distance or the layer's size, which no sample asks for yet.
