### D423. Colourising keeps the HSL lightness

- **Decision:** `hue-saturation` in `colorize` builds each colour at its own HSL lightness, halfway between its greatest and least channel, where it took its luma. `colorize-lightness` moves that lightness as before ([D328](D328-light-burst-keeps-only-its-rays.md)). The CPU and the GPU kernel do the same.
- **Why:** luma was never measured, since the colourised layers seen before were grey, where the two are the same. An excluded sample colourises blue pictures that the project holds as files, so what goes into the effect is known px by px, and one frame of the reference shows what comes out at rest. Halfway between the reference's greatest and least channel is the lightness it was built at:

  | Source, mean of a band of colours | Luma | HSL lightness | Reference |
  | --- | --- | --- | --- |
  | 0, 32, 68 | 27 | 34 | 34 |
  | 8, 84, 157 | 69 | 82 | 82 |
  | 16, 113, 197 | 93 | 107 | 107 |
  | 55, 193, 252 | 158 | 153 | 150 |
  | 148, 250, 255 | 220 | 201 | 189 |

  The last rows are few px of thin light, which the encoded reference blurs.
- **Consequences:** a colourised blue is lighter than before, a colourised yellow or white-hot edge darker, and greys draw as they did.
