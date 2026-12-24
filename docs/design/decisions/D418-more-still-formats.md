### D418. TIFF, WebP and BMP pictures are read

- **Decision:** a picture file may be TIFF, WebP or BMP as well as PNG or JPEG, everywhere a scene names one, and an import uses footage in those files. Each is a row in the table of formats and is recognised by how it starts.
  - All give 8 bits a channel, taken as sRGB, with alpha where the file has it. In a TIFF that is the channel its tags call alpha, divided out where they say the colours were multiplied by it. In a BMP it is what the header has a mask for; the unused fourth byte of a 32-bit file is not alpha.
  - 16-bit TIFF samples round to the nearest of 256 levels. A TIFF of floats, inks or a palette is an error that names what it holds, not a picture in the wrong colours.
  - Of a file with several pictures it is the first.
  - TIFF and WebP go through a decoder crate each, private to the rasteriser as the others are ([D37](D037-engines-stay-behind-our-own-types.md)). BMP is read by our own code.
- **Why:** projects are cut with stills in these formats, and one of them left its layer empty with "footage in a format it cannot read".
- **Rejected:** a decoder crate for BMP: the one tried reads rows of 1 and 4 bits a pixel without their padding, so most widths came out sheared.
