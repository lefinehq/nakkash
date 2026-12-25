### D424. A map lies on the canvas an adjusting layer adjusts

- **Decision:** where an effect of an adjusting layer reads another layer (`displacement-map`, `set-matte`, `lens-blur` and the others that lay a map or matte on a box), the box it is laid on is the canvas of the composition, seen from the adjusting layer, and not the layer's own box. An adjusting layer without a box already did so ([D209](D209-a-layer-without-a-box-meets-the-canvas-it-sits-on.md)). Where the layer adjusts stays its own box, and its effects' points stay in its coordinates.
- **Why:** what an adjusting layer gives its effects is the picture under it, which is the size of the canvas. m820 shows it: one of its adjusting layers is moved 560 px right, so it adjusts the right half of the frame, and reads a video of noise as its displacement map. Error over the frame at 0, 0.5 and 1 s, with the map's middle laid

  | On | 0 s | 0.5 s | 1 s |
  | --- | --- | --- | --- |
  | the layer's middle (before) | 0.0199 | 0.0300 | 0.0226 |
  | the middle of the part that shows | 0.0164 | 0.0267 | 0.0229 |
  | the canvas's middle | 0.0104 | 0.0121 | 0.0131 |

  The strips the original tears the picture into then match one by one. Another moment of the video, before or after, is worse than its own at every frame, so it was not a fault of time.
- **Consequences:** only an adjusting layer that is moved, or not the canvas's size with a map stretched over it or wrapped, draws differently. In the local corpus that is m820 alone among the scored samples.
- **Not settled:** the sizes a scaled or turned adjusting layer reads its map at. No sample has one with a reference that can match.
