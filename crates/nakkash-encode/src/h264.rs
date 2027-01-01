//! H.264 in software where the system has no encoder of its own: Cisco's
//! OpenH264 library, which Cisco licenses the format's patents for, loaded at
//! run time from the codec store ([D13], [D184]).
//!
//! The library is never built into nakkash or shipped with it. `nakkash codecs
//! fetch` downloads Cisco's own build, pinned by hash in [`H264_LIBRARIES`],
//! into the store ([`codec_store`]); a render takes it from there with its
//! hash checked, offline ([D14]). The binding is `openh264` with only its
//! run-time loading: none of the library's source is compiled in.
//!
//! [D13]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D013-codec-licence-policy.md
//! [D14]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D014-no-network-while-rendering.md
//! [D184]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D184-h-264-on-linux-from-a-fetched-library.md

use std::path::{Path, PathBuf};

use nakkash_baked::Store;
use nakkash_format::{Diagnostic, Kind, Result, Sha256};
use openh264::OpenH264API;
use openh264::encoder::{
    BitRate, Complexity, Encoder, EncoderConfig, FrameRate, FrameType, IntraFramePeriod, QpRange,
    RateControlMode, UsageType, VuiConfig,
};
use openh264::formats::YUVSlices;

use crate::rate::RateControl;
use crate::video::{DecoderConfig, Frame, Packet, VideoEncoder, VideoQuality, VideoSpec};

/// A target rate, in bits per second, that no frame reaches, so the
/// quantizer alone sets the quality: under the 288 Mbit/s the library allows
/// at its level, 5.2.
const UNREACHED_BITRATE: u32 = 240_000_000;

/// The command that fetches the libraries.
pub const FETCH_COMMAND: &str = "nakkash codecs fetch";

/// The notice Cisco's licence asks to be shown with its library.
pub const H264_NOTICE: &str = "OpenH264 Video Codec provided by Cisco Systems, Inc.";

/// One build of the H.264 library, as its maker publishes it: a bzip2
/// archive of one shared library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PinnedLibrary {
    /// The platform it runs on, `linux-x86_64`.
    pub platform: &'static str,
    /// The library's version.
    pub version: &'static str,
    /// The archive, on its maker's own server.
    pub url: &'static str,
    /// The archive's SHA-256, lowercase hex.
    pub archive_sha256: &'static str,
    /// The archive's size in bytes.
    pub archive_size: u64,
    /// The library's SHA-256, lowercase hex: its name in the store.
    pub sha256: &'static str,
    /// The library's size in bytes.
    pub size: u64,
}

impl PinnedLibrary {
    /// The library's hash, parsed.
    ///
    /// # Panics
    /// Never: the pins are tested to parse.
    pub fn hash(&self) -> Sha256 {
        self.sha256.parse().expect("a pinned hash parses")
    }
}

/// The H.264 library's builds, version 2.6.0, measured and pinned on
/// 2026-12-16. The library hashes are also the ones the binding accepts.
/// macOS renders with the system's encoder; its build is pinned so the
/// encoder can be tested there.
pub const H264_LIBRARIES: &[PinnedLibrary] = &[
    PinnedLibrary {
        platform: "linux-x86_64",
        version: "2.6.0",
        url: "https://ciscobinary.openh264.org/libopenh264-2.6.0-linux64.8.so.bz2",
        archive_sha256: "27ab53323c110b76214c1c72222f459d17febbcd1e252136cadc292b0308d75b",
        archive_size: 634_264,
        sha256: "2f0cde7c6a6abcf5cae76942894ea42897fa677bce4ed6c91a24dd1b041d5f04",
        size: 1_731_128,
    },
    PinnedLibrary {
        platform: "linux-aarch64",
        version: "2.6.0",
        url: "https://ciscobinary.openh264.org/libopenh264-2.6.0-linux-arm64.8.so.bz2",
        archive_sha256: "a78aea7970150f46bcd3bb7994c9e6dd90bd7a9ea785920f5a73f6964e3fcda7",
        archive_size: 619_371,
        sha256: "12e7b33623667cdab0e575170c147b1b36eadb77d0d2aa7ceb5afd3e58902140",
        size: 1_492_120,
    },
    PinnedLibrary {
        platform: "macos-aarch64",
        version: "2.6.0",
        url: "https://ciscobinary.openh264.org/libopenh264-2.6.0-mac-arm64.dylib.bz2",
        archive_sha256: "6db362ee5abdab572311aeadb96d3f44b0617d9a4a4b9f4db4cb5ac4d968da71",
        archive_size: 482_124,
        sha256: "052e98bfcf7a9167d22f3bbb3f5988ef79065591f36af8b52924b22b13624551",
        size: 1_207_136,
    },
    PinnedLibrary {
        platform: "windows-x86_64",
        version: "2.6.0",
        url: "https://ciscobinary.openh264.org/openh264-2.6.0-win64.dll.bz2",
        archive_sha256: "dab5f2a872777f9a58b69bfa9fbcf20d9f82f2d6ec91383fd70bff49bd34ac9f",
        archive_size: 452_053,
        sha256: "2076cb5675ec6c1a4c70e7a2a322552f547b6eeed649d6dfcd9e02a543b24691",
        size: 978_520,
    },
];

/// This machine's platform as [`PinnedLibrary::platform`] names it.
pub fn platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// The pinned H.264 library for this platform, if there is one.
pub fn h264_library_here() -> Option<&'static PinnedLibrary> {
    let here = platform();
    H264_LIBRARIES.iter().find(|pinned| pinned.platform == here)
}

/// The codec store under the cache folder `cache_root`: `codecs/files/`,
/// each file named by its SHA-256.
pub fn codec_store(cache_root: &Path) -> Store {
    Store::new(cache_root.join("codecs").join("files"))
}

/// The codec libraries a render may load, found before it starts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CodecLibraries {
    h264: Option<PathBuf>,
}

impl CodecLibraries {
    /// No libraries: only the codecs built in.
    pub fn none() -> Self {
        Self::default()
    }

    /// The libraries `store` holds for this platform, each with its hash
    /// checked.
    ///
    /// # Errors
    /// A diagnostic when a library is there with other bytes than its pin.
    pub fn in_store(store: &Store) -> Result<Self> {
        let h264 = match h264_library_here() {
            Some(pinned) => store.checked_path(&pinned.hash())?,
            None => None,
        };
        Ok(Self { h264 })
    }

    /// The libraries with the H.264 library at `path`, which must be one of
    /// the pinned builds.
    pub fn with_h264(path: impl Into<PathBuf>) -> Self {
        Self {
            h264: Some(path.into()),
        }
    }

    /// The H.264 library, when there is one.
    pub fn h264(&self) -> Option<&Path> {
        self.h264.as_deref()
    }
}

/// Each quality's quantizer, from 0 (lossless) to 51, and how hard the
/// encoder searches.
fn settings(quality: VideoQuality) -> (u8, Complexity) {
    match quality {
        VideoQuality::Draft => (34, Complexity::Low),
        VideoQuality::Web => (22, Complexity::Medium),
        VideoQuality::Master => (10, Complexity::High),
    }
}

/// The coarsest quantizer H.264 has.
const MAX_QP: u8 = 51;

/// The library's rate control for one encode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LibraryRate {
    /// Whether the library aims at `bitrate`, in its bitrate mode, rather
    /// than keeping to the quantizers in its quality mode.
    pub(crate) aims: bool,
    /// Bits a second.
    pub(crate) bitrate: u32,
    /// The finest and the coarsest quantizer a frame may take.
    pub(crate) qp: (u8, u8),
}

/// The library's rate control for a quality's quantizer `qp` as `rate`
/// asks ([D208]): with no ceiling, every frame at `qp` under a rate no
/// frame reaches; with a ceiling, its quality mode with the ceiling as its
/// target and `qp` as the finest quantizer; with a bitrate, its bitrate
/// mode, again never finer than `qp`. Either way frames the quality
/// already keeps whole spend no more, and those it cannot are held to the
/// rate. The library cannot plan over a video's length, so a known frame
/// count changes nothing.
///
/// [D208]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D208-a-video-aims-at-its-quality-under-a-bitrate-ceiling.md
pub(crate) fn rate_control(qp: u8, rate: RateControl) -> LibraryRate {
    match rate {
        RateControl::Quality { ceiling: None } => LibraryRate {
            aims: false,
            bitrate: UNREACHED_BITRATE,
            qp: (qp, qp),
        },
        RateControl::Quality {
            ceiling: Some(bitrate),
        } => LibraryRate {
            aims: false,
            bitrate: bitrate.bits().min(UNREACHED_BITRATE),
            qp: (qp, MAX_QP),
        },
        RateControl::Average { bitrate, .. } => LibraryRate {
            aims: true,
            bitrate: bitrate.bits().min(UNREACHED_BITRATE),
            qp: (qp, MAX_QP),
        },
    }
}

/// An H.264 encoder on the loaded library: one slice on one thread, so the
/// same frames give the same bytes on any machine of a platform.
pub(crate) struct LoadedH264 {
    encoder: Encoder,
    width: usize,
    height: usize,
    /// The first sequence and picture parameter sets, for the container.
    sps: Option<Vec<u8>>,
    pps: Option<Vec<u8>>,
    frames: u64,
}

impl LoadedH264 {
    /// An encoder of `spec`-sized frames at `quality`, spending bits as
    /// `rate` says, with a keyframe at least every `keyframe_interval`
    /// frames, on the library at `library`.
    pub(crate) fn new(
        spec: VideoSpec,
        quality: VideoQuality,
        rate: RateControl,
        keyframe_interval: u32,
        library: &Path,
    ) -> Result<Self> {
        if !spec.width.is_multiple_of(2) || !spec.height.is_multiple_of(2) {
            return Err(Diagnostic::new(
                Kind::Invalid,
                format!("H.264 at {}x{}", spec.width, spec.height),
            )
            .expected("an even width and height for H.264, or `--codec av1`"));
        }
        let api =
            OpenH264API::from_blob_path(&*nakkash_machine::library_path(library)).map_err(|e| {
                Diagnostic::new(
                    Kind::Invalid,
                    format!("the H.264 library {} does not load: {e}", library.display()),
                )
                .expected(format!("a library fetched by `{FETCH_COMMAND}`"))
            })?;
        let (qp, complexity) = settings(quality);
        // Without a bitrate, the quality mode with a rate no frame reaches
        // and one quantizer allowed: every frame at `qp`. The mode without
        // rate control ignores the quantizer asked for.
        let rate = rate_control(qp, rate);
        let config = EncoderConfig::new()
            .usage_type(UsageType::CameraVideoRealTime)
            .rate_control_mode(match rate.aims {
                true => RateControlMode::Bitrate,
                false => RateControlMode::Quality,
            })
            .bitrate(BitRate::from_bps(rate.bitrate))
            .qp(QpRange::new(rate.qp.0, rate.qp.1))
            .complexity(complexity)
            .skip_frames(false)
            .max_frame_rate(FrameRate::from_hz(spec.fps as f32))
            .intra_frame_period(IntraFramePeriod::from_num_frames(keyframe_interval))
            .num_threads(1)
            .vui(VuiConfig::bt709());
        let encoder = Encoder::with_api_config(api, config).map_err(|e| {
            Diagnostic::new(
                Kind::Invalid,
                format!("the H.264 encoder refuses its settings: {e}"),
            )
        })?;
        Ok(Self {
            encoder,
            width: spec.width as usize,
            height: spec.height as usize,
            sps: None,
            pps: None,
            frames: 0,
        })
    }
}

impl VideoEncoder for LoadedH264 {
    fn encode(&mut self, frame: &Frame) -> Result<Vec<Packet>> {
        let Frame::Yuv420(planes) = frame else {
            return Err(Diagnostic::new(
                Kind::Invalid,
                "the H.264 encoder takes 4:2:0 frames without alpha",
            ));
        };
        let chroma = self.width / 2;
        let source = YUVSlices::new(
            (&planes.y, &planes.cb, &planes.cr),
            (self.width, self.height),
            (self.width, chroma, chroma),
        );
        let stream = self
            .encoder
            .encode(&source)
            .map_err(|e| Diagnostic::new(Kind::Invalid, format!("the H.264 encoder: {e}")))?;
        let keyframe = match stream.frame_type() {
            FrameType::IDR => true,
            FrameType::I | FrameType::P | FrameType::IPMixed => false,
            other => {
                return Err(Diagnostic::new(
                    Kind::Invalid,
                    format!("the H.264 encoder made a {other:?} frame"),
                ));
            }
        };
        let mut sample = Sample::default();
        for layer in (0..stream.num_layers()).filter_map(|i| stream.layer(i)) {
            for nal in (0..layer.nal_count()).filter_map(|i| layer.nal_unit(i)) {
                sample.add(nal);
            }
        }
        self.sps = self.sps.take().or(sample.sps);
        self.pps = self.pps.take().or(sample.pps);
        let packet = Packet {
            data: sample.data,
            frame: self.frames,
            keyframe,
        };
        self.frames += 1;
        Ok(vec![packet])
    }

    fn finish(&mut self) -> Result<Vec<Packet>> {
        // No frame is held back: the encoder makes no B-frames.
        Ok(Vec::new())
    }

    fn config(&self) -> DecoderConfig {
        DecoderConfig::Avc {
            record: avc_record(
                self.sps.as_deref().unwrap_or_default(),
                self.pps.as_deref().unwrap_or_default(),
            ),
        }
    }
}

/// One frame's units as a container holds them: each prefixed by its
/// length in four bytes, the parameter sets taken out for the record.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Sample {
    pub(crate) data: Vec<u8>,
    pub(crate) sps: Option<Vec<u8>>,
    pub(crate) pps: Option<Vec<u8>>,
}

impl Sample {
    /// Adds one unit as the library writes it, after a start code.
    pub(crate) fn add(&mut self, unit: &[u8]) {
        let unit = strip_start_code(unit);
        let Some(&header) = unit.first() else {
            return;
        };
        match header & 0x1f {
            7 => self.sps = self.sps.take().or_else(|| Some(unit.to_vec())),
            8 => self.pps = self.pps.take().or_else(|| Some(unit.to_vec())),
            _ => {
                self.data
                    .extend_from_slice(&(unit.len() as u32).to_be_bytes());
                self.data.extend_from_slice(unit);
            }
        }
    }
}

/// `unit` without the three- or four-byte start code before it.
pub(crate) fn strip_start_code(unit: &[u8]) -> &[u8] {
    match unit {
        [0, 0, 0, 1, rest @ ..] | [0, 0, 1, rest @ ..] => rest,
        _ => unit,
    }
}

/// The decoder configuration record of one sequence and one picture
/// parameter set, with four-byte unit lengths (ISO/IEC 14496-15, 5.3.3.1).
/// The library writes baseline-family profiles, whose record ends there.
pub(crate) fn avc_record(sps: &[u8], pps: &[u8]) -> Vec<u8> {
    let byte = |i: usize| sps.get(i).copied().unwrap_or_default();
    let mut record = vec![1, byte(1), byte(2), byte(3), 0xfc | 3, 0xe0 | 1];
    record.extend_from_slice(&(sps.len() as u16).to_be_bytes());
    record.extend_from_slice(sps);
    record.push(1);
    record.extend_from_slice(&(pps.len() as u16).to_be_bytes());
    record.extend_from_slice(pps);
    record
}

#[cfg(test)]
#[path = "../tests/unit/h264.rs"]
mod tests;
