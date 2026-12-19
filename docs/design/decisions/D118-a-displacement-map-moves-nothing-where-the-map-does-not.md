### D118. A displacement map moves nothing where the map does not reach

- **Decision:** `displacement-map` moves a point of its layer only where its map, laid as `behaviour` says, reaches: centred, the map's box moved onto the layer's middle; stretched, the layer's box; tiled, everywhere. Elsewhere the point stays where it is. `Lay::reach` gives the box, and the CPU and the GPU kernel test the point against it the same way.
- **Why:**
  - m820's glitch adjustment layers (1080×1920) read a 1920×1080 noise video, centred (the default). The map covers y 420 to 1500; above and below it we read clear black, level 0, and moved the whole frame by the full negative displacement: 103 px down, leaving a black band at the top. The reference leaves the frame there as it is and glitches only the band the map covers.
  - Measured against `development` f925c96f (pixels as a58e7197), whole manifest, the pre-registered rule with the eight scored samples that use the effect as the set (m569 m574 m750 m751 m779 m785 m820 m839): mean failing content 34.65 → 33.72 %, error 0.1291 → 0.1255. m820 40.23 → 32.86 % (error 0.0656 → 0.0369); no other sample moves. No sample of the 198 is worse beyond the band, and the seven samples passing every frame still pass.
- **Not now:** what the reference renderer reads from a map's transparent pixels inside its box; no sample in the corpus tells it apart.
