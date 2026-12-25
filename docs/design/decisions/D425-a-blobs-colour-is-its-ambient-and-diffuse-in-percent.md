### D425. A blob's colour is its ambient and diffuse in percent

- **Decision:** `blob` shows `ambient` percent of the layer's colour unlit, where it showed that many two-hundredths, and gives back `diffuse` percent of it in the light, whatever the light's `intensity`. The intensity strengthens the highlight alone. A flat blob at the rest values, 75 and 25, facing the light, so shows its layer's colour as it is. This replaces that part of [D139](D139-a-blob-is-a-softened-level-lit-as-a-surface.md); the rest of it stays.
- **Why:**
  - `glass` and `sphere-map` have the same shading controls, at the same rest values, and read `ambient` in percent ([D269](D269-glass-refracts-and-shades-through-a-bump-height-map.md), [D272](D272-sphere-map-projects-a-layer-onto-a-lit-sphere.md)). The 200 was fitted on m819 when the glow over the blob spread a band of full light around it. A darker blob hid that band. The glow has been put right since ([D236](D236-a-glow-brighter-than-1-keeps-its-blurred-coverage.md), [D193](D193-a-glow-spreads-four-thirds-as-far-as-a-blur.md)), and the blob stayed dark: its gold lettering was half as bright as the original's, and too few of its px reached the glow for the white glints.
  - m819 stores 75, 25 and an intensity of 50. Error over the frame, by what share of its colour a flat part of the blob shows:

    | Share | | 1.0 s | 2.5 s | 5.5 s | 9.5 s |
    | --- | --- | --- | --- | --- | --- |
    | 0.5 | before | 0.0501 | 0.0311 | 0.0260 | 0.0218 |
    | 0.875 | both in percent, the diffuse at the intensity | 0.0213 | 0.0150 | 0.0137 | 0.0104 |
    | 1 | this decision | 0.0139 | 0.0097 | 0.0107 | 0.0092 |
    | 1.125 | | 0.0164 | 0.0104 | 0.0108 | 0.0101 |

    The highlight is right at the intensity: at twice it, the last three frames go to 0.0098, 0.0125 and 0.0130.
- **Not settled:** m819 is the one sample with the effect, and its blob is mostly flat. It settles the sum of the two shares, not how a slope divides them: other splits with the same sum lie within 0.0002. Whether `glass` and `sphere-map` give back their diffuse light at the intensity is not known either. They keep it.
