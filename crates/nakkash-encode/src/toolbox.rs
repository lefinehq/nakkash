//! H.264, HEVC and ProRes 4444 from the system's VideoToolbox on macOS ([D48]), behind
//! [`VideoEncoder`].
//!
//! The system's encoders aim at a quality or at an average bitrate, chosen
//! when a session starts, and have no quality held under a ceiling
//! ([D208]): a rate limit set beside a quality becomes the rate aimed at,
//! and a rate set on a running session is not taken. So a quality's
//! session counts its bits against a [`Budget`], and once the frames have
//! overdrawn it, the next frame starts a session aimed at the ceiling,
//! which spends less on frames that need less. The two sessions set the
//! stream up alike, so the file holds one configuration; when they do not,
//! the quality's session goes on.
//!
//! [D48]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D048-unsafe-code-lives-only-in-platform-bindings.md
//! [D208]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D208-a-video-aims-at-its-quality-under-a-bitrate-ceiling.md

use nakkash_format::{Diagnostic, Kind, Result};
use nakkash_videotoolbox::{
    Codec as System, Encoder, Error, Image, Planes as SystemPlanes, Settings,
};

use crate::rate::{Bitrate, Budget, RateControl, Steer};
use crate::video::{DecoderConfig, Frame, Packet, VideoEncoder, VideoQuality, VideoSpec};

/// A keyframe at least this often, in frames, so a player can seek.
const MAX_KEYFRAME_INTERVAL: u32 = 240;

/// Each quality's setting, from 0 (smallest) to 1 (closest to the frames).
fn quality_of(quality: VideoQuality) -> f32 {
    match quality {
        VideoQuality::Draft => 0.35,
        VideoQuality::Web => 0.8,
        VideoQuality::Master => 0.9,
    }
}

/// The codec's name as people write it.
fn label(codec: System) -> &'static str {
    match codec {
        System::H264 => "H.264",
        System::Hevc => "HEVC",
        System::ProRes4444 => "ProRes 4444",
    }
}

/// The system's encoder for one codec.
pub(crate) struct Toolbox {
    /// The session frames go to now.
    encoder: Encoder,
    /// What it was set up with.
    settings: Settings,
    /// The frames of the sessions before it: its packets' numbers go on
    /// from there.
    offset: u64,
    /// The frames it has taken.
    frames: u64,
    /// While a quality's session runs under a ceiling: the budget it
    /// spends, and the ceiling the next session aims at once it is
    /// overdrawn.
    ceiling: Option<(Budget, Bitrate)>,
    /// While a session aims at a bitrate over a known length: what keeps
    /// the whole video on it.
    steer: Option<Steer>,
    /// The configuration both sessions are decoded with, once a second
    /// one has started.
    record: Option<Vec<u8>>,
}

impl Toolbox {
    /// An encoder of `spec`-sized frames in `codec` at `quality`, spending
    /// bits as `rate` says.
    pub(crate) fn new(
        spec: VideoSpec,
        codec: System,
        quality: VideoQuality,
        rate: RateControl,
    ) -> Result<Toolbox> {
        let mut settings = Settings {
            codec,
            width: spec.width,
            height: spec.height,
            fps: spec.fps,
            quality: quality_of(quality),
            keyframe_interval: MAX_KEYFRAME_INTERVAL,
            average_bitrate: None,
        };
        let ceiling = match rate {
            RateControl::Quality { ceiling } => {
                ceiling.map(|ceiling| (Budget::new(ceiling, spec.fps), ceiling))
            }
            RateControl::Average { bitrate, .. } => {
                settings.average_bitrate = Some(bitrate.bits());
                None
            }
        };
        let steer = match rate {
            RateControl::Average {
                bitrate,
                frames: Some(frames),
            } => Some(Steer::new(bitrate, frames, spec.fps)),
            _ => None,
        };
        let encoder = Encoder::new(settings).map_err(|e| {
            Diagnostic::new(
                Kind::Invalid,
                format!(
                    "this Mac cannot encode {} at {}x{}: {e}",
                    label(codec),
                    spec.width,
                    spec.height
                ),
            )
            .expected("another codec, such as `av1`")
        })?;
        Ok(Toolbox {
            encoder,
            settings,
            offset: 0,
            frames: 0,
            ceiling,
            steer,
            record: None,
        })
    }

    /// The system's failure, as a diagnostic.
    fn failure(&self, error: &Error) -> Diagnostic {
        Diagnostic::new(
            Kind::Invalid,
            format!(
                "the system's {} encoder: {error}",
                label(self.settings.codec)
            ),
        )
    }

    /// The session's packets, numbered among the video's frames.
    fn number(&self, packets: Vec<nakkash_videotoolbox::Packet>) -> Vec<Packet> {
        packets
            .into_iter()
            .map(|p| packet(p, self.offset))
            .collect()
    }

    /// Hands `image` to a session aimed at `ceiling` on average, after
    /// every packet of the quality's session; or, when the two would set
    /// the stream up otherwise, to the quality's session, for good.
    fn aim_at(&mut self, ceiling: Bitrate, image: Image<'_>) -> Result<Vec<Packet>> {
        let held = self.encoder.finish().map_err(|e| self.failure(&e))?;
        let mut packets = self.number(held);
        let settings = Settings {
            average_bitrate: Some(ceiling.bits()),
            ..self.settings
        };
        let mut next = Encoder::new(settings).map_err(|e| self.failure(&e))?;
        let mut first = next.encode(image).map_err(|e| self.failure(&e))?;
        first.extend(next.finish().map_err(|e| self.failure(&e))?);
        let joined = match (self.settings.codec, next.config(), self.encoder.config()) {
            (_, Some(next), Some(own)) if next == own => Some(own),
            (System::H264, Some(next), Some(own)) => higher_level(&own, &next),
            _ => None,
        };
        if let Some(record) = joined {
            self.record = Some(record);
            self.offset += self.frames;
            self.frames = 1;
            self.encoder = next;
            self.settings = settings;
            packets.extend(self.number(first));
        } else {
            let own = self.encoder.encode(image).map_err(|e| self.failure(&e))?;
            self.frames += 1;
            packets.extend(self.number(own));
        }
        Ok(packets)
    }
}

impl VideoEncoder for Toolbox {
    fn encode(&mut self, frame: &Frame) -> Result<Vec<Packet>> {
        let image = match frame {
            Frame::Yuv420(planes) => Image::Yuv420(SystemPlanes {
                y: &planes.y,
                cb: &planes.cb,
                cr: &planes.cr,
            }),
            Frame::Ayuv16(frame) => Image::Ayuv16(&frame.samples),
        };
        let overdrawn = match &self.ceiling {
            Some((budget, ceiling)) if budget.overdrawn() => Some(*ceiling),
            _ => None,
        };
        let packets = match overdrawn {
            Some(ceiling) => {
                self.ceiling = None;
                self.aim_at(ceiling, image)?
            }
            None => {
                let packets = self.encoder.encode(image).map_err(|e| self.failure(&e))?;
                self.frames += 1;
                self.number(packets)
            }
        };
        if let Some((budget, _)) = &mut self.ceiling {
            budget.frame();
            for packet in &packets {
                budget.spend(packet.data.len() as u64 * 8);
            }
        }
        if let Some(steer) = &mut self.steer {
            for packet in &packets {
                steer.spend(packet.data.len() as u64 * 8);
            }
            if let Some(aim) = steer.frame() {
                self.encoder
                    .set_average_bitrate(aim)
                    .map_err(|e| self.failure(&e))?;
            }
        }
        Ok(packets)
    }

    fn finish(&mut self) -> Result<Vec<Packet>> {
        let packets = self.encoder.finish().map_err(|e| self.failure(&e))?;
        Ok(self.number(packets))
    }

    fn config(&self) -> DecoderConfig {
        let record = self
            .record
            .clone()
            .or_else(|| self.encoder.config())
            .unwrap_or_default();
        match self.settings.codec {
            System::H264 => DecoderConfig::Avc { record },
            System::Hevc => DecoderConfig::Hevc { record },
            System::ProRes4444 => DecoderConfig::ProRes,
        }
    }
}

/// Where an H.264 decoder configuration record with one sequence parameter
/// set holds the level: once in the record's head, once in the set.
const AVC_LEVELS: [usize; 2] = [3, 11];

/// Of two H.264 configuration records that differ in their level alone, as
/// the system's encoder sets it from the rate aimed at, the one of the
/// higher level, under which the frames of both decode: a level only bounds
/// what a decoder must keep up with. `None` when they differ otherwise.
fn higher_level(own: &[u8], next: &[u8]) -> Option<Vec<u8>> {
    let one_set = |record: &[u8]| {
        record.len() > AVC_LEVELS[1] && record.get(5).is_some_and(|sets| sets & 0x1f == 1)
    };
    if own.len() != next.len() || !one_set(own) || !one_set(next) {
        return None;
    }
    let differs_only_in_level = own
        .iter()
        .zip(next)
        .enumerate()
        .all(|(i, (a, b))| a == b || AVC_LEVELS.contains(&i));
    let level = |record: &[u8]| (record[AVC_LEVELS[0]], record[AVC_LEVELS[1]]);
    match (differs_only_in_level, level(own), level(next)) {
        (true, (a, sa), (b, sb)) if a == sa && b == sb => {
            Some(if b > a { next } else { own }.to_vec())
        }
        _ => None,
    }
}

/// A session's packet, its frame counted from `offset`.
fn packet(packet: nakkash_videotoolbox::Packet, offset: u64) -> Packet {
    Packet {
        data: packet.data,
        frame: offset + packet.frame,
        keyframe: packet.keyframe,
    }
}

#[cfg(test)]
#[path = "../tests/unit/toolbox.rs"]
mod tests;
