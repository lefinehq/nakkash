### D443. Curves are broken into lines a 256th of a px close

- **Decision:** the renderer breaks the curves of every path, stroke, mask and letter into lines itself, no further than 1/256 px from the curve, before it hands them to the rasteriser. A stroke is widened to its outline to the same closeness first. Lines go through as they are.
  - Letters are drawn from their outlines too. Fonts with coloured glyphs still go through the rasteriser's own runs.
- **Why:**
  - The rasteriser takes a line for a curve where they are up to 1/4 px apart, and works out coverage exactly from there. A pixel on such an edge is up to a quarter off. A dot, a rounded corner or a letter of a few px is a polygon.
  - Its tolerance is fixed inside a crate below the one we have a temporary fork of ([D304](D304-the-crates-publish-with-a-temporary-vello-cpu-fork.md)). Breaking curves here needs no second fork.
  - 1/256 px is one of 255 levels at most, so no pixel can tell. The number of lines grows with the square root of the closeness: 8 where the rasteriser would take 1.
- **Measured** on the `.aep` corpus, before and after on the same machine and fonts, together with the other engine changes of the Lottie import: 85 content errors fell and 16 rose, the most by 0.0021 and by 0.0007. Of 1932 frames 648 pass where 645 did. The whole run takes 1.8 % longer.
- **Consequence:** every curved edge changes by a few levels, in scenes and imports alike.
- **Not chosen:**
  - A finer grid drawn and averaged down: four times the pixels for what a few more lines do.
  - A setting. No scene wants its circles less round.
