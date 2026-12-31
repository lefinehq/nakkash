### D441. A Lottie file imports as its player draws it

- **Decision:** the scene is what [lottie-web](https://github.com/airbnb/lottie-web), the format's original player, shows with its SVG renderer, and not what the project the file came from looked like. Layers, shapes, masks and effects go through the one mapper under the names they were exported from. Where the player differs from that project, its layers are made to match the player:
  - **Not drawn:** merged paths are drawn apart, a mask's feather and layer styles are left out, mask modes the player does not know add. The report names each.
  - **Space:** layers are laid flat without perspective and in their order. Layers turned out of the picture's plane get a camera so far away that it sees none. Depth alone changes nothing, so a layer that is only deep stays flat.
  - **Effects** run before a layer is placed, where `.aep` runs those of a continuously drawn layer after (`EffectSpace::Own`).
  - **The background** is transparent, `"bg":"#00000000"`: a player draws over the page.
  - **Time:** the first frame is the one the file starts on, and the length is in whole frames.
- **Why:** nobody has the project any more, and people know the file by what the player shows. That can be measured, frame by frame.
- **Measured** by drawing each file with the player over white and over black and holding both against our frames with the rule of [Quality](../quality.md). Over one background a wrong alpha can pass.
- **Not chosen:** drawing what the specification describes where it says more than the player does (feather, merging). The result would differ from every page the file is on, and nothing could check it.
