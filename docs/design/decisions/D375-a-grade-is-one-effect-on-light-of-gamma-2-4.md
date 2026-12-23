### D375. A grade is one effect on light of gamma 2.4

- **Decision:** `grade` holds the ten basic corrections of a colour grade: `exposure` (the key), `temperature`, `magenta`, `contrast`, `highlights`, `shadows`, `whites`, `blacks`, `saturation` and `vibrance`. All rest where they change nothing, and a control at rest is left out of the arithmetic, so a grade at rest keeps every bit.
  - On light, a level to the power 2.4 with Rec. 709's luminance: white balance, then `saturation`, `whites` and `blacks`.
  - Then on the levels themselves: `contrast`, `exposure`, `highlights`, `shadows` and `vibrance`.
  - Every step holds its result from 0 to 1. The straight colour is corrected and its alpha kept.
  - The control from green to magenta is `magenta`, not `tint`: an item names its kind by a key, and `tint` is a kind.
- **Why a new effect:**
  - `exposure` works on the light of the sRGB curve and clips. An exposure here is a gain on levels of 2^(stops / 2.4) that falls towards white, so white stays and a bright colour keeps its hue.
  - `hue-saturation` works in hue, saturation and lightness, `brightness-contrast` on levels by a line or a fixed curve, and `levels` has one gamma and two ends per channel. None is any of these controls at any setting.
  - Ten effects in a row would spell a grade as ten items, whose order is then the author's to get right.
- **Evidence:** measurements published by the open repository `mirage-hq/Tesseract-Converter` (MIT), in its notes on the project format and the provenance files of its colour fixtures. Each figure is the mean and the largest difference, in 8-bit levels, between a render of a colour ramp under one control and a simpler grade the repository describes. No render is published. So each control was held to its figures: the same ramp under `grade`, against the same simpler grade, must differ by as much. No code was copied.

  | Control | Setting | Published | `grade` |
  |---|---|---|---|
  | `exposure` | -0.5, +0.5 | 1.4 / 3, 5.7 / 32 | 1.36 / 3, 7.33 / 32 |
  | `temperature` | -1, +1 | 1.7 / 5, 6.9 / 19 | 1.66 / 5, 6.85 / 19 |
  | `magenta` | -1, +1 | 22.7 / 59, 11.6 / 34 | 22.71 / 59, 11.57 / 34 |
  | `contrast` | -0.5, +0.5 | 4.0 / 12, 2.3 / 12 | 4.10 / 12, 2.19 / 11 |
  | `highlights` | -0.5, +0.5 | 6.2 / 21, 6.1 / 19 | 6.48 / 21, 6.09 / 19 |
  | `shadows` | -0.5, +0.5 | 6.7 / 20, 6.8 / 22 | 6.70 / 20, 6.72 / 20 |
  | `whites` | -0.5, +0.5 | 16.5 / 34, 14.9 / 47 | 16.53 / 34, 14.94 / 47 |
  | `blacks` | -0.5, +0.5 | 2.6 / 37, 5.2 / 37 | 2.61 / 37, 5.18 / 37 |
  | `saturation` | 0.5, 1.5 | 13.3 / 83, 5.0 / 61 | 13.27 / 83, 5.13 / 61 |
  | `vibrance` | -0.5 | 20.1 / 118 | 20.15 / 118 |

  Exposure above 0 is the one that misses by more than half a level: 1.6 in the mean at half a stop.

  Colours the repository states outright: greys 92 and 163 at two stops become 144 and 218.5 (147.9 and 217.0 here), and pure red without saturation becomes 134 (134). The mean colour of a chart is within 0.4 levels at half a stop, and within 1.2 under nine controls at once.
- **What the evidence does not settle:**
  - Two pictures as far from a third are not the same picture. The figures bound a control's strength and form; they are not a comparison with the original, and none was made.
  - The order of the steps: the one combined figure is fitted nearly as well by others.
  - Settings past half of a control's range, exposures past two stops, and `vibrance` above 0, which is the repository's own reading, 2.0 mean and 15 at most from its render.
- **Consequence:** `quality` (D341) leaves out a scene whose grade multiplies a level of rounding past its rule: the shares the controls are of their mosts add up. It leaves out one with `saturation` above 1 or `blacks` below 0 too, which are steep near black: half a level there becomes 27 at a saturation of 2, and 5 to 7 with `blacks` below 0.
