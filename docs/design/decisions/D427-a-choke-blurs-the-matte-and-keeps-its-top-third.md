### D427. A choke blurs the matte and keeps its top third

- **Decision:** `simple-choker` with a choke above 0 blurs the layer's alpha by a Gaussian of 0.4 px per unit of the choke, makes clear what falls to two thirds or less, and stretches what lies above that to the whole range. Nothing gets more alpha than it had. Before, the alpha was eroded by a disc as wide as the choke. A choke below 0 still dilates by a disc: no sample has one.
- **Why:** an erosion leaves a matte of one level as it is, and the original does not.
  - m636 fades a box in under a choke of 1.75, by a fill whose opacity goes evenly from 0 to 1 in 1.55 s. The original shows nothing until the opacity is 0.66, then climbs 2.9 times as fast to full. On the preview's frames:

    | Opacity | 0.710 | 0.753 | 0.796 | 0.839 | 0.882 | 0.925 | 0.969 |
    | --- | --- | --- | --- | --- | --- | --- | --- |
    | Original | 0.145 | 0.267 | 0.392 | 0.522 | 0.647 | 0.776 | 0.902 |
    | From two thirds up | 0.130 | 0.259 | 0.388 | 0.517 | 0.646 | 0.775 | 0.907 |

  - The blur is what moves the edge of an opaque matte then. Its width is measured on two other samples, m778 and m801, which choke opaque text by 10, and both have their least error at the same two numbers. All frames, by the blur at two thirds, and by the level at 0.4:

    | | Before | 0.36 | 0.40 | 0.43 | 0.47 | level 0.60 | level 0.63 | level 0.70 |
    | --- | --- | --- | --- | --- | --- | --- | --- | --- |
    | m778 | 0.0184 | 0.0203 | 0.0163 | 0.0179 | 0.0228 | 0.0200 | 0.0178 | 0.0169 |
    | m801 | 0.0176 | 0.0197 | 0.0164 | 0.0189 | 0.0240 | 0.0200 | 0.0179 | 0.0177 |

    The columns 0.36 and 0.47 were run with the level at 0.66.
  - m790, which chokes by 15 and 40, goes from 0.0086 to 0.0085, and m565, which chokes by 1, does not move.
- **Consequences:** the box m636 showed at 1 s, where the original is still black, is gone. A line thinner than the blur is wide disappears, where it faded.
- **Not settled:** the shape of the blur. A Gaussian fits; a box was not told apart from it.
