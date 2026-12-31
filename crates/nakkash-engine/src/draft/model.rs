//! The JSON of a draft: one timeline of tracks, whose segments refer by id
//! to a pool of materials, and the project's own file, which lists the media
//! it has imported.
//!
//! The format has no public description. What is written here follows
//! [what is known of it](https://github.com/lefinehq/nakkash/blob/main/docs/design/draft-export.md),
//! which says what each fact rests on.

use std::ops::Range;

use nakkash_hash::ContentHasher;
use serde_json::{Map, Value as Json, json};

use super::blank;
use super::keys::{Handle, Key};

/// The generation of the timeline's format.
const VERSION: u32 = 360_000;
/// The revision of the format, and the version of the application that wrote
/// it, as they stand together in a project: a draft without them is refused.
/// The earliest pair whose files are described field by field, so that every
/// later application reads it as a project of its past.
const REVISION: (&str, &str) = ("163.0.0", "8.3.0");

/// The length a still picture is said to have, in µs: three hours.
pub(crate) const STILL: i64 = 10_800_000_000;

/// The order texts are drawn in starts here: above every picture.
const TEXT_ORDER: usize = 14_000;

/// The properties that take keys, by their names in the format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
pub(crate) enum Moving {
    /// Across, in halves of the canvas from its middle.
    #[strum(serialize = "KFTypePositionX")]
    X,
    /// Up, in halves of the canvas from its middle.
    #[strum(serialize = "KFTypePositionY")]
    Y,
    /// The scale across, and down too on a segment with one scale.
    #[strum(serialize = "KFTypeScaleX")]
    ScaleX,
    /// The scale down.
    #[strum(serialize = "KFTypeScaleY")]
    ScaleY,
    /// The turn, clockwise, in degrees.
    #[strum(serialize = "KFTypeRotation")]
    Turn,
    /// The opacity of a picture, 0 to 1.
    #[strum(serialize = "KFTypeAlpha")]
    Opacity,
    /// The opacity of a text, 0 to 1: the other name moves pictures only.
    #[strum(serialize = "KFTypeGlobalAlpha")]
    TextOpacity,
    /// The gain of a sound.
    #[strum(serialize = "KFTypeVolume")]
    Volume,
}

/// Where a segment's picture stands when it does not move, and for one that
/// does, at its start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Stand {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) scale: [f64; 2],
    pub(crate) turn: f64,
    pub(crate) opacity: f64,
    /// Mirrored top to bottom.
    pub(crate) mirrored: bool,
    /// Whether both scales are one, at every frame.
    pub(crate) uniform: bool,
}

impl Stand {
    /// A picture as large as the canvas, over all of it.
    pub(crate) const WHOLE: Stand = Stand {
        x: 0.0,
        y: 0.0,
        scale: [1.0, 1.0],
        turn: 0.0,
        opacity: 1.0,
        mirrored: false,
        uniform: true,
    };
}

/// What kind of track a segment lies on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lane {
    /// A picture or a clip.
    Picture,
    /// A text.
    Text,
    /// A sound.
    Sound,
}

/// A segment to lay on the timeline.
#[derive(Debug, Clone)]
pub(crate) struct Segment {
    pub(crate) lane: Lane,
    /// The id of its material.
    pub(crate) material: String,
    /// The frames it shows in.
    pub(crate) frames: Range<usize>,
    /// Where in its file it starts, in µs; `None` for a text, which has none.
    pub(crate) source: Option<i64>,
    /// How fast its file plays.
    pub(crate) speed: f64,
    /// Its gain.
    pub(crate) volume: f64,
    /// Its place; `None` for a sound.
    pub(crate) stand: Option<Stand>,
    /// The properties that move, each with the keys and the channel of them
    /// it reads.
    pub(crate) moving: Vec<(Moving, Vec<Key>, usize)>,
    /// Materials of its own besides those every segment has, by id.
    pub(crate) extra: Vec<String>,
}

/// A track being filled: the frames of its segments and their JSON.
type Track = Vec<(Range<usize>, Json)>;

/// A draft being put together.
#[derive(Debug)]
pub(crate) struct Draft {
    width: f64,
    height: f64,
    fps: f64,
    frames: usize,
    name: String,
    /// How many ids were given.
    ids: u64,
    pools: Map<String, Json>,
    /// The tracks of pictures, texts and sounds, each back to front.
    tracks: [Vec<Track>; 3],
    /// The media the project has imported.
    bin: Vec<Json>,
}

impl Draft {
    pub(crate) fn new(name: &str, size: (f64, f64), fps: f64, frames: usize) -> Draft {
        Draft {
            width: size.0,
            height: size.1,
            fps,
            frames,
            name: name.to_owned(),
            ids: 0,
            pools: blank::of("pools"),
            tracks: Default::default(),
            bin: Vec::new(),
        }
    }

    /// The canvas's size in px.
    pub(crate) fn size(&self) -> (f64, f64) {
        (self.width, self.height)
    }

    /// When `frame` starts, in µs. Lengths are differences of these, so
    /// neighbouring segments meet.
    pub(crate) fn time(&self, frame: usize) -> i64 {
        // Cut and not rounded, as the format's own files have it.
        (frame as f64 * 1e6 / self.fps + 1e-3).floor() as i64
    }

    /// An id no other thing in the draft has, the same for the same scene.
    pub(crate) fn id(&mut self) -> String {
        self.ids += 1;
        let hash = ContentHasher::new("draft id")
            .bytes(self.name.as_bytes())
            .u64(self.ids)
            .finish();
        let hex = format!("{hash:032X}");
        format!(
            "{}-{}-{}-{}-{}",
            &hex[..8],
            &hex[8..12],
            hex[12..16].to_lowercase(),
            &hex[16..20],
            &hex[20..]
        )
    }

    /// Adds `material` to the pool `pool` under a new id, which it returns.
    pub(crate) fn add(&mut self, pool: &str, mut material: Json) -> String {
        let id = self.id();
        material["id"] = json!(id);
        self.pools[pool]
            .as_array_mut()
            .expect("every pool is a list")
            .push(material);
        id
    }

    /// Adds a file to the media the project has imported, once, and returns the
    /// id its material names it by. A clip that names none is shown as
    /// missing.
    pub(crate) fn import(
        &mut self,
        path: &str,
        kind: &str,
        size: (u32, u32),
        length: i64,
    ) -> String {
        if let Some(known) = self.bin.iter().find(|file| file["file_Path"] == path) {
            return known["id"].as_str().unwrap_or_default().to_owned();
        }
        let id = self.id();
        let name = path.rsplit('/').next().unwrap_or(path);
        let whole = json!({"start": -1, "duration": -1});
        self.bin.push(json!({
            "ai_group_type": "", "create_time": -1, "duration": length, "enter_from": 0,
            "extra_info": name, "file_Path": path, "height": size.1, "id": id, "import_time": -1,
            "import_time_ms": -1, "item_source": 1, "material_color_tag": "", "md5": "",
            "metetype": kind, "roughcut_time_range": whole, "sub_time_range": whole, "type": 0,
            "width": size.0,
        }));
        id
    }

    /// Lays `segment` on the lowest track of its kind above every segment
    /// already laid that shows at the same time: segments are laid back to
    /// front, and a track holds one at a time.
    pub(crate) fn lay(&mut self, segment: Segment) {
        let speed = self.add(
            "speeds",
            json!({"type": "speed", "mode": 0, "speed": segment.speed, "curve_speed": null}),
        );
        let mut refs = vec![speed];
        match segment.lane {
            Lane::Text => {
                refs = vec![self.add(
                    "material_animations",
                    json!({"type": "sticker_animation", "animations": [], "multi_language_current": "none"}),
                )];
            }
            lane => {
                refs.push(self.add("placeholder_infos", json!({
                    "type": "placeholder_info", "meta_type": "none", "res_path": "", "res_text": "",
                    "error_path": "", "error_text": "",
                })));
                if lane == Lane::Picture {
                    refs.push(self.add("canvases", json!({
                        "type": "canvas_color", "color": "", "blur": 0.0, "image": "",
                        "album_image": "", "image_id": "", "image_name": "", "source_platform": 0,
                        "team_id": "",
                    })));
                }
                refs.push(self.add(
                    "sound_channel_mappings",
                    json!({
                        "type": "", "audio_channel_mapping": 0, "is_config_open": false,
                    }),
                ));
                refs.push(self.add(
                    "vocal_separations",
                    json!({
                        "type": "vocal_separation", "choice": 0, "removed_sounds": [],
                        "time_range": null, "production_path": "", "final_algorithm": "",
                        "enter_from": "",
                    }),
                ));
            }
        }
        refs.extend(segment.extra.iter().cloned());
        let json = self.segment(&segment, &refs);
        let tracks = &mut self.tracks[segment.lane as usize];
        let meets = |other: &Range<usize>| {
            other.start < segment.frames.end && segment.frames.start < other.end
        };
        let track = tracks
            .iter()
            .rposition(|track| track.iter().any(|(frames, _)| meets(frames)))
            .map_or(0, |below| below + 1);
        if track == tracks.len() {
            tracks.push(Vec::new());
        }
        let at = tracks[track].partition_point(|(frames, _)| frames.start < segment.frames.start);
        tracks[track].insert(at, (segment.frames.clone(), json));
    }

    fn segment(&mut self, segment: &Segment, refs: &[String]) -> Json {
        let start = self.time(segment.frames.start);
        let length = self.time(segment.frames.end) - start;
        let scaled = |us: i64| (us as f64 * segment.speed).round() as i64;
        let keyframes: Vec<Json> = segment
            .moving
            .iter()
            .map(|(what, keys, channel)| {
                // The keys of a file's segment stand at times of the file.
                let times: Vec<i64> = keys
                    .iter()
                    .map(|key| self.time(segment.frames.start + key.frame) - start)
                    .map(|own| segment.source.unwrap_or(0) + scaled(own))
                    .collect();
                let frame = 1e6 / self.fps * segment.speed;
                let list: Vec<Json> = keys
                    .iter()
                    .zip(times)
                    .map(|(key, time)| {
                        let point = key.points[*channel];
                        let straight = point.into.is_straight() && point.out.is_straight();
                        let handle =
                            |h: Handle| json!({"x": round(h.frames * frame), "y": round(h.value)});
                        json!({
                            "id": self.id(),
                            "curveType": if straight { "Line" } else { "FreeCurveInOut" },
                            "time_offset": time,
                            "left_control": handle(point.into),
                            "right_control": handle(point.out),
                            "values": [round(point.value)],
                            "string_value": "",
                            "graphID": "",
                        })
                    })
                    .collect();
                json!({
                    "id": self.id(), "material_id": "", "property_type": <&str>::from(what),
                    "keyframe_list": list,
                })
            })
            .collect();
        let picture = segment.lane == Lane::Picture;
        let clip = segment.stand.map(|s| {
            json!({
                "scale": {"x": round(s.scale[0]), "y": round(s.scale[1])},
                "rotation": round(s.turn),
                "transform": {"x": round(s.x), "y": round(s.y)},
                "flip": {"vertical": s.mirrored, "horizontal": false},
                "alpha": round(s.opacity),
            })
        });
        blank::over(
            "segment",
            json!({
            "id": self.id(),
            "source_timerange": segment.source.map(|from| json!({"start": from, "duration": scaled(length)})),
            "target_timerange": {"start": start, "duration": length},
            "speed": segment.speed,
            // A sound played faster is higher too.
                        "is_tone_modify": segment.lane == Lane::Sound && segment.speed != 1.0,
            "volume": round(segment.volume),
            "clip": clip,
            "uniform_scale": segment.stand.map(|s| json!({"on": s.uniform, "value": 1.0})),
            "material_id": segment.material,
            "extra_material_refs": refs,
            "enable_lut": picture,
            "enable_adjust": picture,
            "enable_hsl": picture,
            "hdr_settings": picture
                            .then(|| json!({"mode": 1, "intensity": 1.0, "nits": 1000})),
            "common_keyframes": keyframes,
            }),
        )
    }

    /// The timeline's file.
    pub(crate) fn timeline(&mut self) -> Json {
        let mut tracks = Vec::new();
        for (lane, laid) in [Lane::Picture, Lane::Text, Lane::Sound]
            .into_iter()
            .zip(std::mem::take(&mut self.tracks))
        {
            for (level, track) in laid.into_iter().enumerate() {
                let index = tracks.len();
                let mut segments: Vec<Json> = track.into_iter().map(|(_, json)| json).collect();
                for segment in &mut segments {
                    segment["track_render_index"] = json!(index);
                    segment["render_index"] = json!(match lane {
                        Lane::Picture => level,
                        Lane::Text => TEXT_ORDER + level,
                        Lane::Sound => 0,
                    });
                }
                let (kind, over) = match lane {
                    // The first is the main track, and the others lie over it.
                    Lane::Picture => ("video", if level == 0 { 0 } else { 2 }),
                    Lane::Text => ("text", 0),
                    Lane::Sound => ("audio", 0),
                };
                tracks.push(json!({
                    "id": self.id(), "type": kind, "flag": over, "attribute": 0, "name": "",
                    "is_default_name": true, "segments": segments,
                }));
            }
        }
        let platform = json!({
            "os": if cfg!(target_os = "windows") { "windows" } else { "mac" },
            "os_version": "", "app_id": 359_289, "app_version": REVISION.1, "app_source": "cc",
            "device_id": "", "hard_disk_id": "", "mac_address": "",
        });
        blank::over(
            "timeline",
            json!({
            "id": self.id(),
            "version": VERSION,
            "new_version": REVISION.0,
            "duration": self.time(self.frames),
            "fps": self.fps,
            "canvas_config": {
                            "ratio": "original", "width": self.width, "height": self.height, "background": null,
                        },
            "tracks": tracks,
            "materials": self.pools,
            "platform": platform,
            "last_modified_platform": platform,
            }),
        )
    }

    /// The project's own file: its name, its length and its media. `folder`
    /// is where it is put, and `now` the time, in µs.
    pub(crate) fn project(&mut self, folder: &std::path::Path, now: u64) -> Json {
        let path = |p: &std::path::Path| p.to_string_lossy().replace('\\', "/");
        let bins: Vec<Json> = [0, 1, 2, 3, 6, 7, 8]
            .into_iter()
            .map(|kind| {
                let value = if kind == 0 {
                    json!(self.bin)
                } else {
                    json!([])
                };
                json!({"type": kind, "value": value})
            })
            .collect();
        blank::over(
            "project",
            json!({
            "draft_fold_path": path(folder),
            "draft_id": self.id(),
            "draft_materials": bins,
            "draft_name": self.name,
            "draft_root_path": folder.parent().map(path).unwrap_or_default(),
            "tm_draft_create": now,
            "tm_draft_modified": now,
            "tm_duration": self.time(self.frames),
            }),
        )
    }
}

/// `n` to six decimals, as the format's own files keep numbers.
fn round(n: f64) -> f64 {
    let rounded = (n * 1e6).round() / 1e6;
    // No negative zero.
    rounded + 0.0
}
