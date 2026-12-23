### D385. Windows, stacks and mattes of a composition of nodes

- **Decision:** the import of [D361](D361-a-composition-of-nodes-imports-as-stacks-of-layers.md) carries these tools with what the scene already draws:
  - **`Crop`** is a composition of the window's size with the picture moved in it. The offset is that of the window's bottom left corner from the picture's, in px, and the window may reach past the picture. Several layers move by a null, so what lies outside the picture's frame still comes into the window.
  - **`MultiMerge`** is a stack of layers over its background, the first of its order lowest, each shown while its switch is on.
  - **`SetDomain`** that sets a domain is a mask along its sides. A domain without an area leaves nothing.
  - **A picture as a mask** is a matte: its alpha cuts the layer. A `BitmapMask` of a picture's alpha is the same.
  - **`ChannelBoolean`** that only takes channels: colours that change places or go out are the `shift-channels` effect; with an opaque alpha the pictures it takes from are added over black.
  - **`AlphaMultiply`** right after a `ChannelBoolean` that gave the picture another alpha is that picture over black, cut to the alpha.
  - **`MatteControl`**: a garbage matte takes its picture away, or keeps it when it is inverted; a matte cleared in a mask takes the mask away; a solid one lies over black; one copied from the foreground's alpha, and multiplied, cuts the picture.
  - A tool whose input gives no picture no longer has its settings named in the report. The tool that gave none is.
- **Why over black:** these files keep colours multiplied by their alpha, and these tools change one without the other. The scene keeps the two apart. Colours `P` multiplied by a new alpha `m` are the picture over black, matted by `m`, whatever its alpha was: exact, and with no guess about whether a picture is opaque.
- **Evidence**, from openly licensed files that only make sense so. No original frame shows any of these tools:
  - `Crop`: one macro cuts a cube's six faces out of a cross of 4 by 3 faces, by name: the bottom one at 0, the front at one side, the top at two. Others lay faces around a picture and widen the window with a negative offset to show them.
  - `MultiMerge`: characters whose first layers are called `MouthBase` and `EyeBase`, with the mouths and closed eyes after them.
  - `SetDomain`: sides are fractions with y up. Files state `Right = 0`, `Top = 0` for a layer that is to be blank, and -0.1 to 1.1 for a picture with a margin.
  - `ChannelBoolean`: 0 to 3 are the foreground's channels, 4 leaves one alone, 5 to 8 are the background's, 15 is black, 16 white, 30 the matte. Read from pictures for coloured glasses, from tools called `_ClearAlpha` and `ChannelBooleansMatte`, and from one file that splits a picture in three with nothing on the foreground, so that then 0 to 3 are the background's.
  - `MatteControl`: 4 copies alpha, 5 is solid, 6 clears. Read from tools called `Opaque` and `RemovalMatt`, and from a marker that wipes in by a cleared matte. A garbage matte takes away where a label is cut out of a filled box, and its inverted form keeps the part a zoom starts from.
- **Not confirmed:** that a picture as a mask counts by its alpha when the file does not say; that layers of an order other than ascending lie in that order.
- **Left out, and named:** operations on two pictures (sums, products, differences), which equal a blend mode only over an opaque picture; an alpha changed without the colours; `AlphaMultiply` on any other picture, which darkens soft edges; mattes combined by one colour or by an operation; a `BitmapMask` of lightness, or between two levels; placement and blending of a `MultiMerge`'s layers, which no file states.
