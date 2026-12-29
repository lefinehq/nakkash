### D467. What a composition draws by chance is known

- **Context:** three tools of a composition of nodes place things by chance: copies of a picture that stray (`Fuse.Duplicate`), shapes that stray (`sJitter`), and a number that wanders (`PerturbNumber`). The import drew none of it, since a guess would put every copy elsewhere.
- **Decision:** the import draws the same numbers. The file states the seed, and the generators are public ones:
  - a copy of a picture takes twelve numbers of the combined Tausworthe generator TW223, seeded as LuaJIT seeds it: across, up, two for its pivot, two for its size, its turn, four for its colours and how much it shows. How far each is blurred comes after the twelve of every copy, two numbers each; below 0 it is not blurred.
  - a shape takes numbers of a Mersenne Twister, MT19937, started anew for each shape at the seed plus 23,567 times its number: how wide, how high, how far turned, across and up. It is sized, then turned, about its own place, wherever its copies have carried that.
  - a wandering number is one line through the noise Perlin described in 2001, along the first of its three axes.
- **How they were found:** by looking only at what the original draws. Rows of discs give each copy's place to a hundredth of a px, and a number can be read exactly; the generator whose numbers they are was then searched for among the published ones.
- **Measured:** the places of 16 copies and more with five seeds to a thousandth of the picture's width, sizes to 4e-4, and the wandering number to 5e-6 over 300 frames.
- **Limits:** how a copy's colours stray is known but not drawn, shapes that stray anew at each frame are drawn as at the first, and points of one shape that stray are left where they are. The import names each.
