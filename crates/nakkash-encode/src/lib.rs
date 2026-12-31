//! Step 5 (Encode): turns drawn frames into a video file ([D46]).
//!
//! The crate knows nothing about scenes. A [`VideoWriter`] takes frames of
//! straight RGBA8 pixels, in order, and writes a file:
//!
//! 1. [`colour`] turns each frame into BT.709 Y′CbCr 4:2:0, the planes every
//!    codec gets;
//! 2. a [`VideoEncoder`] compresses them into packets;
//! 3. a [`Muxer`] writes the packets into a container, with the sound
//!    [`encode_sound`] made of the [`Soundtrack`] the writer was given.
//!
//! Every codec follows the licence policy of [D13]: nothing GPL and no
//! patent-encumbered software encoder is compiled in. H.264 off macOS comes
//! from a library fetched from its maker and loaded at run time ([`h264`]).
//!
//! [D13]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D013-codec-licence-policy.md
//! [D46]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D046-video-is-encoded-in-a-crate-of-its-own-behind-one-codec.md

mod av1;
pub mod colour;
#[cfg(feature = "fetch")]
pub mod fetch;
mod fit;
#[cfg_attr(
    target_os = "macos",
    allow(
        dead_code,
        reason = "macOS encodes H.264 with the system's encoder; the module is tested there"
    )
)]
pub mod h264;
mod mp4;
mod rate;
mod sound;
#[cfg(target_os = "macos")]
mod toolbox;
mod video;

pub use colour::{Ayuv16, Planes};
pub use fit::check_fit;
pub use h264::CodecLibraries;
pub use rate::{
    BUDGET_SECONDS, Bitrate, Budget, FileSize, MAX_BITRATE, MIN_BITRATE, RateControl, SIZE_MARGIN,
    STEER_SECONDS, Steer, VideoSettings,
};
pub use sound::{AAC_FRAMES, EncodedSound, Soundtrack, encode_sound};
pub use video::{
    Codec, Container, DecoderConfig, Frame, Muxer, Packet, VideoEncoder, VideoQuality, VideoSpec,
    VideoWriter,
};
