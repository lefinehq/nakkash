//! H.264, HEVC and ProRes 4444 from the system's VideoToolbox, and AAC from
//! its AudioToolbox, on macOS ([D48]).
//!
//! The system's encoders run on the media engine where the Mac has one, and
//! in software where it has not, and Apple's licence covers the codecs
//! ([D13]). This crate wraps one compression session in a safe `Encoder`:
//! planes in, packets out. It is the one crate of the workspace allowed
//! unsafe code, for the calls into the system's frameworks, and every
//! unsafe block says why it is sound. It knows nothing of nakkash's own
//! types; `nakkash-encode` puts it behind its codec trait.
//!
//! A safe `Decoder` wraps one decompression session the same way: samples
//! in, in decode order, pictures out, whose planes `nakkash-video` turns
//! into colour behind its own decoder trait ([D60]).
//!
//! [D13]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D013-codec-licence-policy.md
//! [D48]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D048-unsafe-code-lives-only-in-platform-bindings.md
//! [D60]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D060-h-264-footage-decodes-through-the-system-decoder.md
#![cfg(target_os = "macos")]

mod aac;
mod decoder;
mod encoder;

pub use aac::{Aac, FRAMES_PER_PACKET, encode_aac};
pub use decoder::{Biplanar, Decoder, Picture, Record, Samples};
pub use encoder::{Codec, Encoder, Error, Image, Packet, Planes, Settings};
