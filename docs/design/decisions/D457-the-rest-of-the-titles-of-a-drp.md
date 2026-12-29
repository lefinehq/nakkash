### D457. The rest of the titles of a .drp

- **Context:** after [D456](D456-texts-of-a-composition-of-nodes-stand-in-space.md) 31 of the 111 titles the original application comes with were still drawn otherwise than there. As before, each rule is read from projects made in that application, each different in one setting, and from its own frames of them.
- **Decision:** the import follows them. What needed something new of the engine has a record of its own: scenes ([D458](D458-scenes-of-letters-and-lights-in-space.md)), layers near the camera ([D459](D459-a-layer-close-to-the-camera-is-drawn-as-large-as-it-lands.md)), a prism and blocks ([D460](D460-a-prism-and-blocks-of-a-size.md)), depths of a camera ([D461](D461-a-camera-cuts-what-is-too-near-and-fades-what-is-far.md)), cylinders ([D462](D462-a-3d-layer-may-be-rolled-round-a-cylinder.md)), glows and wheels ([D463](D463-glows-a-key-of-light-and-the-tint-of-a-wheel.md)) and rows that slip ([D464](D464-rows-slip-as-a-television-shows-them.md)). The rest:
  - **Gradients that move:** between two keys of a gradient each colour goes straight from where and what it is in the one to where and what it is in the other. A gradient that repeats, forwards or to and fro, is drawn with its colours repeated.
  - **Letters along an outline** are each moved aside the way they face there, and a gradient over words begins anew with each letter.
  - **Letters that turn about a place of their own** (`CharacterPivot` and the like) do so about that place, in widths of the picture from the middle of their foot.
  - **A mask made of a text** takes the alpha of its letters alone.
  - **Words several tools share** (`PublishText`) are read where they are published.
  - **Copies** (`Duplicate`) are each moved, sized and turned one step further than the one below. Of a number of copies that is not whole the last one shows as far as the rest of it says.
  - **The size of a text** (`DataWindow`) read by an expression is that of its letters as the scene sets them in its fonts: the scene is written, the text measured, and the scene written again. The edges are those of the outermost px the letters touch and one more.
  - **The line along a mask** (`Solid` off) is as strong as the mask's `Level`, also where that moves.
  - **What is computed at each frame**, such as the way of a text whose lines spread while it hangs otherwise, is kept in keys that come within 0.01 px of it. Before, they came within 1 % of how far it goes.
- **How it is drawn:** any text may have a `gradient` whose colours move, by a `gradient` item in its `animate` list.
- **Limits:** the import names each of these where a file has it.
  - Tools that draw at random or by a noise whose rule the frames do not show: `FastNoise` and what is displaced by it, `Perturb`, `Shake`, and shapes that jitter.
  - The size of a text that moves, or is drawn in several parts, read by an expression: the value kept in the file is used. So is it where an expression reads how high a text stands, by its upper or its lower edge alone.
  - The outline of a text turned in depth is as thick on the frame as the text says there, and here it turns with it.
- **Measured:** of the 111 titles 101 are as the original draws them, by the rule of [D455](D455-what-the-originals-own-frames-of-a-drp-settle.md), and 80 were. The table by group is in [`.drp` import](../drp-import.md).
