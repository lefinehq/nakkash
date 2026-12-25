# The VP6 Decoder from the NihAV Project

This is a tiny sliver of NihAV stripped out: just the VP5/VP6 decoder, and a couple related bits and pieces to make it work.

NihAV is a research multimedia framework with some demonstration tools.

## License

This portion of [NihAV](https://nihav.org) is kindly relicensed by the author to be used by the [Ruffle](https://ruffle.rs) project under the MIT License - see [COPYING](COPYING) for details.

As also noted on: https://codecs.multimedia.cx/nihav-relicensed-code/

## In nakkash

Copied unchanged from the `nihav-vp6` repository at commit `b412f20bb62d3e84a022e34a2cdb08f84584a58f`;
each `Cargo.toml` was given its licence, a description and a `nakkash-` name to be published under,
and a link to `COPYING`; the library names are the original ones (D422). `nakkash-video` decodes
VP6 footage in FLV files with it (D313).
